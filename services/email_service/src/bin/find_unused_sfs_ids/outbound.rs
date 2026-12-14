#[cfg(test)]
mod test;

use std::collections::{BTreeSet, HashSet};
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead as _, BufReader, BufWriter, Write as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

use futures::TryStreamExt as _;
use rootcause::{Report, report};
use sqlx::{
    PgPool,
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
    MappingCatalogStore, SslMode, TargetRefusal, UnusedArtifactStore, ValidatedPostgresTarget,
};

const APPLICATION_NAME: &str = "find_unused_sfs_ids";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// Raw environment values loaded once via `macro_env_var` with redacted `Debug`.
#[derive(Default)]
pub(crate) struct RawEnvConfig {
    pub(crate) environment: Option<String>,
    pub(crate) database_url: Option<String>,
    pub(crate) used_uuids_file: Option<String>,
    pub(crate) all_mappings_file: Option<String>,
    pub(crate) unused_uuids_file: Option<String>,
    pub(crate) extraction_concurrency: Option<String>,
}

impl fmt::Debug for RawEnvConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RawEnvConfig")
            .field("environment", &self.environment)
            .field("has_database_url", &self.database_url.is_some())
            .field("used_uuids_file", &self.used_uuids_file)
            .field("all_mappings_file", &self.all_mappings_file)
            .field("unused_uuids_file", &self.unused_uuids_file)
            .field("extraction_concurrency", &self.extraction_concurrency)
            .finish()
    }
}

impl RawEnvConfig {
    pub(crate) fn load_from_env() -> Result<Self, TargetRefusal> {
        Ok(Self {
            environment: read_optional_env_var("ENVIRONMENT")?,
            database_url: read_optional_env_var("DATABASE_URL")?,
            used_uuids_file: read_optional_env_var("USED_UUIDS_FILE")?,
            all_mappings_file: read_optional_env_var("ALL_MAPPINGS_FILE")?,
            unused_uuids_file: read_optional_env_var("UNUSED_UUIDS_FILE")?,
            extraction_concurrency: read_optional_env_var("EXTRACTION_CONCURRENCY")?,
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

async fn connect_postgres(target: &ValidatedPostgresTarget) -> Result<PgPool, Report> {
    let options = build_postgres_options(target);

    PgPoolOptions::new()
        .min_connections(1)
        .max_connections(2)
        .acquire_timeout(CONNECT_TIMEOUT)
        .connect_with(options)
        .await
        .map_err(|_| {
            report!(
                "could not connect to PostgreSQL at {}",
                target.sanitized_display()
            )
        })
}

/// Strictly read-only PostgreSQL adapter implementing [`MappingCatalogStore`].
///
/// Connects lazily only when `--all-mappings-file` cache is absent so cached runs
/// never open a database connection.
pub(crate) struct PgMappingCatalogStore {
    target: Option<ValidatedPostgresTarget>,
}

impl PgMappingCatalogStore {
    pub(crate) fn new(target: Option<ValidatedPostgresTarget>) -> Self {
        Self { target }
    }
}

impl MappingCatalogStore for PgMappingCatalogStore {
    #[expect(
        clippy::disallowed_methods,
        reason = "find_unused_sfs_ids has no email_sfs_mappings_outbound helper and no offline sqlx::query! cache entry"
    )]
    async fn fetch_all_mapping_destinations(&self) -> Result<Vec<String>, Report> {
        let target = self.target.as_ref().ok_or_else(|| {
            report!(
                "DATABASE_URL is not set (required when --all-mappings-file cache does not exist)"
            )
        })?;
        let pool = connect_postgres(target).await?;

        let mut stream =
            sqlx::query_scalar::<_, String>("SELECT destination FROM public.email_sfs_mappings")
                .fetch(&pool);

        let mut destinations = Vec::new();
        while let Some(destination) = stream
            .try_next()
            .await
            .map_err(|_| report!("failed to fetch email_sfs_mappings destinations"))?
        {
            destinations.push(destination);
        }

        Ok(destinations)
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

/// Preflight artifact inspection summary collected before connecting or prompting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ArtifactPreflight {
    pub(crate) used_uuids_exists: bool,
    pub(crate) cache_exists: bool,
    pub(crate) replacing_existing_output: bool,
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

/// Validate all three artifact paths before connecting or prompting.
///
/// Refuses live or dangling symlinks and non-regular files on ALL three paths (even with
/// `--overwrite --yes`), and refuses an existing `--unused-uuids-file` without `--overwrite`.
pub(crate) fn validate_artifact_paths_preflight(
    used_uuids_file: &Path,
    all_mappings_file: &Path,
    unused_uuids_file: &Path,
    overwrite: bool,
) -> Result<Result<ArtifactPreflight, TargetRefusal>, Report> {
    let used_uuids_exists = match inspect_path(used_uuids_file)? {
        PathState::Symlink => {
            return Ok(Err(TargetRefusal::ArtifactPathIsSymlink {
                label: "--used-uuids-file",
            }));
        }
        PathState::Other => {
            return Ok(Err(TargetRefusal::ArtifactPathNotRegularFile {
                label: "--used-uuids-file",
            }));
        }
        PathState::RegularFile => true,
        PathState::Missing => false,
    };

    let cache_exists = match inspect_path(all_mappings_file)? {
        PathState::Symlink => {
            return Ok(Err(TargetRefusal::ArtifactPathIsSymlink {
                label: "--all-mappings-file",
            }));
        }
        PathState::Other => {
            return Ok(Err(TargetRefusal::ArtifactPathNotRegularFile {
                label: "--all-mappings-file",
            }));
        }
        PathState::RegularFile => true,
        PathState::Missing => false,
    };

    let replacing_existing_output = match inspect_path(unused_uuids_file)? {
        PathState::Symlink => {
            return Ok(Err(TargetRefusal::ArtifactPathIsSymlink {
                label: "--unused-uuids-file",
            }));
        }
        PathState::Other => {
            return Ok(Err(TargetRefusal::ArtifactPathNotRegularFile {
                label: "--unused-uuids-file",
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

    Ok(Ok(ArtifactPreflight {
        used_uuids_exists,
        cache_exists,
        replacing_existing_output,
    }))
}

/// Filesystem adapter implementing [`UnusedArtifactStore`] with strict symlink and UUID checks.
pub(crate) struct FsUnusedArtifactStore {
    used_uuids_file: PathBuf,
    all_mappings_file: PathBuf,
    unused_uuids_file: PathBuf,
}

impl FsUnusedArtifactStore {
    pub(crate) fn new(
        used_uuids_file: PathBuf,
        all_mappings_file: PathBuf,
        unused_uuids_file: PathBuf,
    ) -> Self {
        Self {
            used_uuids_file,
            all_mappings_file,
            unused_uuids_file,
        }
    }
}

impl UnusedArtifactStore for FsUnusedArtifactStore {
    async fn load_used_uuids(&self) -> Result<HashSet<Uuid>, Report> {
        match inspect_path(&self.used_uuids_file)? {
            PathState::Missing => Err(report!(
                "used UUIDs file '{}' does not exist",
                self.used_uuids_file.display()
            )),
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

    async fn load_cached_mapping_uuids(&self) -> Result<Option<BTreeSet<Uuid>>, Report> {
        match inspect_path(&self.all_mappings_file)? {
            PathState::Missing => Ok(None),
            PathState::RegularFile => {
                let list = read_uuid_list(&self.all_mappings_file, "all mappings")?;
                Ok(Some(list.into_iter().collect()))
            }
            PathState::Symlink => Err(report!(
                "refusing to read symlinked all mappings file '{}'",
                self.all_mappings_file.display()
            )),
            PathState::Other => Err(report!(
                "all mappings path '{}' is not a regular file",
                self.all_mappings_file.display()
            )),
        }
    }

    async fn save_mapping_uuids(&self, uuids: &[Uuid]) -> Result<(), Report> {
        ensure_writable_non_symlink(&self.all_mappings_file, "all mappings")?;
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&self.all_mappings_file)
            .map_err(|err| {
                report!(
                    "failed to create all mappings file '{}': {err}",
                    self.all_mappings_file.display()
                )
            })?;
        write_uuids_to_file(file, uuids, &self.all_mappings_file)
    }

    async fn write_unused_uuids(&self, uuids: &[Uuid], overwrite: bool) -> Result<(), Report> {
        ensure_writable_non_symlink(&self.unused_uuids_file, "unused UUIDs")?;
        let mut open_options = OpenOptions::new();
        open_options.write(true);
        if overwrite {
            open_options.create(true).truncate(true);
        } else {
            open_options.create_new(true);
        }

        let file = open_options.open(&self.unused_uuids_file).map_err(|err| {
            report!(
                "failed to open unused UUIDs file '{}' for writing: {err}",
                self.unused_uuids_file.display()
            )
        })?;
        write_uuids_to_file(file, uuids, &self.unused_uuids_file)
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

/// Tracing subscriber emitting only `find_unused_sfs_ids` diagnostics to stderr.
pub(crate) fn subscriber(
    operator_filter: EnvFilter,
    diagnostics: impl for<'a> MakeWriter<'a> + Send + Sync + 'static,
) -> impl Subscriber + Send + Sync {
    // Restrict targets independently of RUST_LOG so transport/DB crates cannot
    // emit credentials or raw URLs even under RUST_LOG=trace.
    let cli_target = filter_fn(|metadata| {
        let target = metadata.target();
        target == "find_unused_sfs_ids" || target.starts_with("find_unused_sfs_ids::")
    });

    tracing_subscriber::registry().with(
        tracing_subscriber::fmt::layer()
            .with_writer(diagnostics)
            .with_span_events(FmtSpan::CLOSE)
            .with_filter(operator_filter)
            .with_filter(cli_target),
    )
}
