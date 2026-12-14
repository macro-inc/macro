#[cfg(test)]
mod test;

use std::collections::HashSet;
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead as _, BufReader, BufWriter, Write as _};
use std::path::{Path, PathBuf};

use rootcause::{Report, report};
use sqlx::{
    FromRow, PgPool,
    postgres::{PgConnectOptions, PgPoolOptions, PgSslMode},
};
use tracing::Subscriber;
use tracing_subscriber::{
    EnvFilter, Layer as _,
    filter::filter_fn,
    fmt::{MakeWriter, format::FmtSpan},
    layer::SubscriberExt as _,
};
use uuid::Uuid;

use crate::core::{
    MessageBody, MessageScanStore, PrefetchBatches, ScanArtifactStore, SslMode, TargetRefusal,
    ValidatedPostgresTarget,
};

const APPLICATION_NAME: &str = "find_used_sfs_ids";

/// Raw environment values loaded once via `macro_env_var` with redacted `Debug`.
#[derive(Default)]
pub(crate) struct RawEnvConfig {
    pub(crate) environment: Option<String>,
    pub(crate) database_url: Option<String>,
    pub(crate) sfs_domain: Option<String>,
    pub(crate) message_ids_file: Option<String>,
    pub(crate) used_uuids_file: Option<String>,
    pub(crate) fetch_batch_size: Option<String>,
    pub(crate) progress_batch_size: Option<String>,
    pub(crate) prefetch_batches: Option<String>,
}

impl fmt::Debug for RawEnvConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RawEnvConfig")
            .field("environment", &self.environment)
            .field("has_database_url", &self.database_url.is_some())
            .field("sfs_domain", &self.sfs_domain)
            .field("message_ids_file", &self.message_ids_file)
            .field("used_uuids_file", &self.used_uuids_file)
            .field("fetch_batch_size", &self.fetch_batch_size)
            .field("progress_batch_size", &self.progress_batch_size)
            .field("prefetch_batches", &self.prefetch_batches)
            .finish()
    }
}

impl RawEnvConfig {
    pub(crate) fn load_from_env() -> Result<Self, TargetRefusal> {
        Ok(Self {
            environment: read_optional_env_var("ENVIRONMENT")?,
            database_url: read_optional_env_var("DATABASE_URL")?,
            sfs_domain: read_optional_env_var("SFS_DOMAIN")?,
            message_ids_file: read_optional_env_var("MESSAGE_IDS_FILE")?,
            used_uuids_file: read_optional_env_var("USED_UUIDS_FILE")?,
            fetch_batch_size: read_optional_env_var("FETCH_BATCH_SIZE")?,
            progress_batch_size: read_optional_env_var("BATCH_SIZE")?,
            prefetch_batches: read_optional_env_var("PREFETCH_BATCHES")?,
        })
    }
}

fn read_optional_env_var(name: &'static str) -> Result<Option<String>, TargetRefusal> {
    macro_env_var::optional_read_env_var(name).map_err(|_| TargetRefusal::NonUtf8EnvVar { name })
}

/// Build strictly read-only `PgConnectOptions` without reading `.pgpass` or reparsing raw URLs.
pub(crate) fn build_postgres_options(target: &ValidatedPostgresTarget) -> PgConnectOptions {
    let ssl_mode = match target.ssl_mode() {
        SslMode::Disable => PgSslMode::Disable,
        SslMode::Allow => PgSslMode::Allow,
        SslMode::Prefer => PgSslMode::Prefer,
        SslMode::Require => PgSslMode::Require,
        SslMode::VerifyCa => PgSslMode::VerifyCa,
        SslMode::VerifyFull => PgSslMode::VerifyFull,
    };

    let mut options = PgConnectOptions::new_without_pgpass()
        .host(target.host())
        .port(target.port())
        .database(target.database())
        .ssl_mode(ssl_mode)
        .application_name(APPLICATION_NAME)
        .options([("default_transaction_read_only", "on")]);

    if let Some(username) = target.username() {
        options = options.username(username);
    }

    if let Some(password) = target.password() {
        options = options.password(password);
    }

    options
}

#[derive(FromRow)]
struct DbMessageBody {
    id: Uuid,
    body_html_sanitized: Option<String>,
}

/// Strictly read-only PostgreSQL adapter implementing [`MessageScanStore`].
pub(crate) struct PgMessageScanStore {
    pool: PgPool,
}

impl PgMessageScanStore {
    pub(crate) async fn connect(
        target: &ValidatedPostgresTarget,
        prefetch_batches: PrefetchBatches,
    ) -> Result<Self, Report> {
        let options = build_postgres_options(target);
        let desired_max = u32::try_from(prefetch_batches.get())
            .unwrap_or(u32::MAX)
            .saturating_add(4)
            .clamp(5, 20);
        let min_connections = desired_max.min(2);

        let pool = PgPoolOptions::new()
            .min_connections(min_connections)
            .max_connections(desired_max)
            .connect_with(options)
            .await
            .map_err(|_| {
                report!(
                    "could not connect to PostgreSQL at {}",
                    target.sanitized_display()
                )
            })?;

        Ok(Self { pool })
    }
}

impl MessageScanStore for PgMessageScanStore {
    #[expect(
        clippy::disallowed_methods,
        reason = "find_used_sfs_ids has no email_sfs_mappings_outbound helper and no offline sqlx::query! cache entry"
    )]
    async fn fetch_all_message_ids(&self) -> Result<Vec<Uuid>, Report> {
        sqlx::query_scalar::<_, Uuid>("SELECT id FROM public.email_messages")
            .fetch_all(&self.pool)
            .await
            .map_err(|_| report!("failed to fetch email_messages IDs"))
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "find_used_sfs_ids has no email_sfs_mappings_outbound helper and no offline sqlx::query! cache entry"
    )]
    async fn fetch_message_bodies_batch(
        &self,
        message_ids: &[Uuid],
    ) -> Result<Vec<MessageBody>, Report> {
        if message_ids.is_empty() {
            return Ok(Vec::new());
        }

        let rows = sqlx::query_as::<_, DbMessageBody>(
            "SELECT id, body_html_sanitized FROM public.email_messages WHERE id = ANY($1)",
        )
        .bind(message_ids)
        .fetch_all(&self.pool)
        .await
        .map_err(|_| report!("failed to fetch email_messages bodies batch"))?;

        Ok(rows
            .into_iter()
            .map(|row| MessageBody {
                id: row.id,
                body_html_sanitized: row.body_html_sanitized,
            })
            .collect())
    }
}

/// Filesystem state observed without following symlinks (`lstat`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PathState {
    Missing,
    RegularFile,
    Symlink,
    Other,
}

/// Inspect `path` without following symlinks so both live and dangling symlinks are detected.
pub(crate) fn inspect_path(path: &Path) -> Result<PathState, Report> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => {
            if metadata.file_type().is_symlink() {
                Ok(PathState::Symlink)
            } else if metadata.file_type().is_file() {
                Ok(PathState::RegularFile)
            } else {
                Ok(PathState::Other)
            }
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(PathState::Missing),
        Err(err) => Err(report!(
            "failed to inspect path '{}': {err}",
            path.display()
        )),
    }
}

/// Validate output and artifact paths before connecting or prompting.
///
/// Refuses live or dangling symlinks (even with `--overwrite`), non-regular files, and an
/// existing `--used-uuids-file` without `--overwrite`. Returns `Ok(Ok(true))` when an existing
/// `--used-uuids-file` will be replaced under `--overwrite`.
pub(crate) fn validate_output_paths_preflight(
    message_ids_file: &Path,
    used_uuids_file: &Path,
    processed_file: &Path,
    overwrite: bool,
) -> Result<Result<bool, TargetRefusal>, Report> {
    let used_exists = match inspect_path(used_uuids_file)? {
        PathState::Symlink => {
            return Ok(Err(TargetRefusal::OutputPathIsSymlink {
                label: "--used-uuids-file",
            }));
        }
        PathState::Other => {
            return Ok(Err(TargetRefusal::OutputPathNotRegularFile {
                label: "--used-uuids-file",
            }));
        }
        PathState::RegularFile => {
            if !overwrite {
                return Ok(Err(TargetRefusal::OutputFileExists));
            }
            true
        }
        PathState::Missing => false,
    };

    match inspect_path(processed_file)? {
        PathState::Symlink => {
            return Ok(Err(TargetRefusal::OutputPathIsSymlink {
                label: "resume checkpoint file",
            }));
        }
        PathState::Other => {
            return Ok(Err(TargetRefusal::OutputPathNotRegularFile {
                label: "resume checkpoint file",
            }));
        }
        PathState::Missing | PathState::RegularFile => {}
    }

    match inspect_path(message_ids_file)? {
        PathState::Symlink => {
            return Ok(Err(TargetRefusal::OutputPathIsSymlink {
                label: "--message-ids-file",
            }));
        }
        PathState::Other => {
            return Ok(Err(TargetRefusal::OutputPathNotRegularFile {
                label: "--message-ids-file",
            }));
        }
        PathState::Missing | PathState::RegularFile => {}
    }

    Ok(Ok(used_exists))
}

/// Filesystem adapter implementing [`ScanArtifactStore`] with symlink refusal on writes.
pub(crate) struct FsScanArtifactStore {
    message_ids_file: PathBuf,
    used_uuids_file: PathBuf,
    processed_file: PathBuf,
}

impl FsScanArtifactStore {
    pub(crate) fn new(
        message_ids_file: PathBuf,
        used_uuids_file: PathBuf,
        processed_file: PathBuf,
    ) -> Self {
        Self {
            message_ids_file,
            used_uuids_file,
            processed_file,
        }
    }
}

impl ScanArtifactStore for FsScanArtifactStore {
    async fn load_cached_message_ids(&self) -> Result<Option<Vec<Uuid>>, Report> {
        match inspect_path(&self.message_ids_file)? {
            PathState::Missing => Ok(None),
            PathState::RegularFile => {
                read_uuid_list(&self.message_ids_file, "message IDs").map(Some)
            }
            PathState::Symlink => Err(report!(
                "refusing to read symlinked message IDs file '{}'",
                self.message_ids_file.display()
            )),
            PathState::Other => Err(report!(
                "message IDs path '{}' is not a regular file",
                self.message_ids_file.display()
            )),
        }
    }

    async fn save_message_ids(&self, ids: &[Uuid]) -> Result<(), Report> {
        ensure_writable_non_symlink(&self.message_ids_file, "message IDs")?;
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&self.message_ids_file)
            .map_err(|err| {
                report!(
                    "failed to create message IDs file '{}': {err}",
                    self.message_ids_file.display()
                )
            })?;
        write_uuids_to_file(file, ids, &self.message_ids_file)
    }

    async fn load_existing_used_uuids(&self) -> Result<HashSet<Uuid>, Report> {
        match inspect_path(&self.used_uuids_file)? {
            PathState::Missing => Ok(HashSet::new()),
            PathState::RegularFile => {
                let list = read_uuid_list(&self.used_uuids_file, "used UUIDs")?;
                Ok(list.into_iter().collect())
            }
            PathState::Symlink => Err(report!(
                "refusing to read symlinked used UUIDs file '{}'",
                self.used_uuids_file.display()
            )),
            PathState::Other => Err(report!(
                "used UUIDs path '{}' is not a regular file",
                self.used_uuids_file.display()
            )),
        }
    }

    async fn load_processed_message_ids(&self) -> Result<HashSet<Uuid>, Report> {
        match inspect_path(&self.processed_file)? {
            PathState::Missing => Ok(HashSet::new()),
            PathState::RegularFile => {
                let list = read_uuid_list(&self.processed_file, "resume checkpoint")?;
                Ok(list.into_iter().collect())
            }
            PathState::Symlink => Err(report!(
                "refusing to read symlinked resume checkpoint file '{}'",
                self.processed_file.display()
            )),
            PathState::Other => Err(report!(
                "resume checkpoint path '{}' is not a regular file",
                self.processed_file.display()
            )),
        }
    }

    async fn reset_outputs_for_overwrite(&self) -> Result<(), Report> {
        ensure_writable_non_symlink(&self.used_uuids_file, "used UUIDs")?;
        let _ = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&self.used_uuids_file)
            .map_err(|err| {
                report!(
                    "failed to truncate used UUIDs file '{}': {err}",
                    self.used_uuids_file.display()
                )
            })?;

        match inspect_path(&self.processed_file)? {
            PathState::Missing => Ok(()),
            PathState::RegularFile => fs::remove_file(&self.processed_file).map_err(|err| {
                report!(
                    "failed to reset resume checkpoint file '{}': {err}",
                    self.processed_file.display()
                )
            }),
            PathState::Symlink => Err(report!(
                "refusing to modify symlinked resume checkpoint file '{}'",
                self.processed_file.display()
            )),
            PathState::Other => Err(report!(
                "resume checkpoint path '{}' is not a regular file",
                self.processed_file.display()
            )),
        }
    }

    async fn append_used_uuids(&self, uuids: &[Uuid]) -> Result<(), Report> {
        if uuids.is_empty() {
            return Ok(());
        }
        append_uuids_safely(&self.used_uuids_file, uuids, "used UUIDs")
    }

    async fn append_processed_message_ids(&self, ids: &[Uuid]) -> Result<(), Report> {
        if ids.is_empty() {
            return Ok(());
        }
        append_uuids_safely(&self.processed_file, ids, "resume checkpoint")
    }
}

fn ensure_writable_non_symlink(path: &Path, label: &'static str) -> Result<(), Report> {
    match inspect_path(path)? {
        PathState::Missing | PathState::RegularFile => Ok(()),
        PathState::Symlink => Err(report!(
            "refusing to write to symlinked {label} file '{}'",
            path.display()
        )),
        PathState::Other => Err(report!(
            "{label} path '{}' is not a regular file",
            path.display()
        )),
    }
}

fn append_uuids_safely(path: &Path, uuids: &[Uuid], label: &'static str) -> Result<(), Report> {
    ensure_writable_non_symlink(path, label)?;

    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|err| {
            report!(
                "failed to open {label} file '{}' for appending: {err}",
                path.display()
            )
        })?;

    write_uuids_to_file(file, uuids, path)
}

fn write_uuids_to_file(file: File, uuids: &[Uuid], path: &Path) -> Result<(), Report> {
    let mut writer = BufWriter::new(file);
    for uuid in uuids {
        writeln!(writer, "{uuid}")
            .map_err(|err| report!("failed to write UUID to file '{}': {err}", path.display()))?;
    }

    writer
        .flush()
        .map_err(|err| report!("failed to flush file '{}': {err}", path.display()))?;
    Ok(())
}

fn read_uuid_list(path: &Path, label: &'static str) -> Result<Vec<Uuid>, Report> {
    let file = File::open(path)
        .map_err(|err| report!("failed to open {label} file '{}': {err}", path.display()))?;
    let reader = BufReader::new(file);
    let mut uuids = Vec::new();

    for (index, line_result) in reader.lines().enumerate() {
        let line_number = index + 1;
        let line = line_result.map_err(|err| {
            report!(
                "failed to read line {line_number} of {label} file '{}': {err}",
                path.display()
            )
        })?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let parsed = Uuid::parse_str(trimmed).map_err(|_| {
            report!(
                "invalid UUID on line {line_number} of {label} file '{}'",
                path.display()
            )
        })?;
        uuids.push(parsed);
    }

    Ok(uuids)
}

/// Tracing subscriber emitting only `find_used_sfs_ids` diagnostics to stderr.
pub(crate) fn subscriber(
    operator_filter: EnvFilter,
    diagnostics: impl for<'a> MakeWriter<'a> + Send + Sync + 'static,
) -> impl Subscriber + Send + Sync {
    // Restrict targets independently of RUST_LOG so transport/DB crates cannot
    // emit credentials, raw URLs, or HTML message bodies even under RUST_LOG=trace.
    let cli_target = filter_fn(|metadata| {
        let target = metadata.target();
        target == "find_used_sfs_ids" || target.starts_with("find_used_sfs_ids::")
    });

    tracing_subscriber::registry().with(
        tracing_subscriber::fmt::layer()
            .with_writer(diagnostics)
            .with_span_events(FmtSpan::CLOSE)
            .with_filter(operator_filter)
            .with_filter(cli_target),
    )
}
