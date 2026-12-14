#[cfg(test)]
mod test;

use std::fmt;
use std::fs::File;
use std::io::{BufRead as _, BufReader};
use std::num::NonZeroUsize;
use std::path::Path;

use futures::stream::{self, Stream};
use rootcause::{Report, report};
use service_urls::StaticFileServiceUrl;
use sqlx::{
    PgPool,
    postgres::{PgConnectOptions, PgPoolOptions, PgSslMode},
};
use static_file_service_client::StaticFileServiceClient;
use tokio::sync::mpsc;
use tracing::Subscriber;
use tracing_subscriber::{
    EnvFilter, Layer as _,
    filter::filter_fn,
    fmt::{MakeWriter, format::FmtSpan},
    layer::SubscriberExt as _,
};
use uuid::Uuid;

use crate::core::{
    BulkDeleteItem, MappingStore, SfsDeleter, SfsItemOutcome, SslMode, TargetRefusal,
    ValidatedInternalAuthKey, ValidatedPostgresTarget, ValidatedSfsUrl, parse_uuid_line,
};

const APPLICATION_NAME: &str = "cleanup_unused_sfs";
const STREAM_CHANNEL_CAPACITY: usize = 1024;

/// Raw environment values loaded once via `macro_env_var` with redacted `Debug`.
#[derive(Default)]
pub(crate) struct RawEnvConfig {
    pub(crate) environment: Option<String>,
    pub(crate) database_url: Option<String>,
    pub(crate) sfs_url: Option<String>,
    pub(crate) override_sfs_url: Option<String>,
    pub(crate) internal_auth_key: Option<String>,
    pub(crate) destination_url_prefix: Option<String>,
    pub(crate) unused_uuids_file: Option<String>,
    pub(crate) bulk_batch_size: Option<String>,
    pub(crate) bulk_concurrency: Option<String>,
}

impl fmt::Debug for RawEnvConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RawEnvConfig")
            .field("environment", &self.environment)
            .field("has_database_url", &self.database_url.is_some())
            .field("sfs_url", &self.sfs_url)
            .field("override_sfs_url", &self.override_sfs_url)
            .field("has_internal_auth_key", &self.internal_auth_key.is_some())
            .field("destination_url_prefix", &self.destination_url_prefix)
            .field("unused_uuids_file", &self.unused_uuids_file)
            .field("bulk_batch_size", &self.bulk_batch_size)
            .field("bulk_concurrency", &self.bulk_concurrency)
            .finish()
    }
}

impl RawEnvConfig {
    pub(crate) fn load_from_env() -> Result<Self, TargetRefusal> {
        Ok(Self {
            environment: read_optional_env_var("ENVIRONMENT")?,
            database_url: read_optional_env_var("DATABASE_URL")?,
            sfs_url: read_optional_env_var("SFS_URL")?,
            override_sfs_url: read_optional_env_var(StaticFileServiceUrl::OVERRIDE_ENV_VAR_NAME)?,
            internal_auth_key: read_optional_env_var("INTERNAL_AUTH_KEY")?,
            destination_url_prefix: read_optional_env_var("DESTINATION_URL_PREFIX")?,
            unused_uuids_file: read_optional_env_var("UNUSED_UUIDS_FILE")?,
            bulk_batch_size: read_optional_env_var("BULK_BATCH_SIZE")?,
            bulk_concurrency: read_optional_env_var("BULK_CONCURRENCY")?,
        })
    }
}

fn read_optional_env_var(name: &'static str) -> Result<Option<String>, TargetRefusal> {
    macro_env_var::optional_read_env_var(name).map_err(|_| TargetRefusal::NonUtf8EnvVar { name })
}

/// Stream the UUIDs file once in constant memory, validating every non-empty line as a strict UUID.
pub(crate) fn validate_and_count_uuids_file(path: &Path) -> Result<usize, Report> {
    let file = File::open(path)
        .map_err(|err| report!("failed to open UUIDs file '{}': {err}", path.display()))?;
    let reader = BufReader::new(file);

    let mut count = 0usize;
    for (index, line_result) in reader.lines().enumerate() {
        let line_number = index + 1;
        let line = line_result.map_err(|err| {
            report!(
                "failed to read line {line_number} of UUIDs file '{}': {err}",
                path.display()
            )
        })?;
        if parse_uuid_line(&line, line_number)
            .map_err(Report::new)?
            .is_some()
        {
            count += 1;
        }
    }

    Ok(count)
}

/// Stream validated UUIDs from a file without loading the entire file into memory.
pub(crate) fn stream_uuids_from_file(
    path: &Path,
) -> Result<impl Stream<Item = Result<Uuid, Report>>, Report> {
    let file = File::open(path)
        .map_err(|err| report!("failed to open UUIDs file '{}': {err}", path.display()))?;
    let path_display = path.display().to_string();
    let (tx, rx) = mpsc::channel(STREAM_CHANNEL_CAPACITY);

    tokio::task::spawn_blocking(move || {
        let reader = BufReader::new(file);
        for (index, line_result) in reader.lines().enumerate() {
            let line_number = index + 1;
            let item = match line_result {
                Ok(line) => match parse_uuid_line(&line, line_number) {
                    Ok(Some(uuid)) => Ok(uuid),
                    Ok(None) => continue,
                    Err(err) => Err(Report::new(err).into_dynamic()),
                },
                Err(err) => Err(report!(
                    "failed to read line {line_number} of UUIDs file '{path_display}': {err}"
                )),
            };

            let is_err = item.is_err();
            if tx.blocking_send(item).is_err() || is_err {
                break;
            }
        }
    });

    Ok(stream::unfold(rx, |mut rx| async move {
        rx.recv().await.map(|item| (item, rx))
    }))
}

/// Build `PgConnectOptions` explicitly without reading `.pgpass` or reparsing raw URLs.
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
        .application_name(APPLICATION_NAME);

    if let Some(username) = target.username() {
        options = options.username(username);
    }

    if let Some(password) = target.password() {
        options = options.password(password);
    }

    options
}

/// PostgreSQL adapter implementing [`MappingStore`] for `public.email_sfs_mappings`.
pub(crate) struct PgMappingStore {
    pool: PgPool,
}

impl PgMappingStore {
    pub(crate) async fn connect(
        target: &ValidatedPostgresTarget,
        concurrency: NonZeroUsize,
    ) -> Result<Self, Report> {
        let options = build_postgres_options(target);
        let max_connections = u32::try_from(concurrency.get())
            .unwrap_or(u32::MAX)
            .saturating_add(5);
        let min_connections = max_connections.min(5);

        let pool = PgPoolOptions::new()
            .min_connections(min_connections)
            .max_connections(max_connections)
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

impl MappingStore for PgMappingStore {
    #[expect(
        clippy::disallowed_methods,
        reason = "email_sfs_mappings has no email_sfs_mappings_outbound delete helper and no offline sqlx::query! cache entry"
    )]
    async fn bulk_delete_mappings(&self, destination_urls: &[String]) -> Result<u64, Report> {
        if destination_urls.is_empty() {
            return Ok(0);
        }

        let result =
            sqlx::query("DELETE FROM public.email_sfs_mappings WHERE destination = ANY($1)")
                .bind(destination_urls)
                .execute(&self.pool)
                .await
                .map_err(|_| report!("failed to bulk delete email_sfs_mappings rows"))?;

        Ok(result.rows_affected())
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "email_sfs_mappings has no email_sfs_mappings_outbound delete helper and no offline sqlx::query! cache entry"
    )]
    async fn delete_mapping(&self, destination_url: &str) -> Result<u64, Report> {
        let result = sqlx::query("DELETE FROM public.email_sfs_mappings WHERE destination = $1")
            .bind(destination_url)
            .execute(&self.pool)
            .await
            .map_err(|_| report!("failed to delete email_sfs_mappings row"))?;

        Ok(result.rows_affected())
    }
}

/// HTTP adapter implementing [`SfsDeleter`] via `StaticFileServiceClient`.
pub(crate) struct HttpSfsDeleter {
    client: StaticFileServiceClient,
}

impl HttpSfsDeleter {
    pub(crate) fn new(
        sfs_url: &ValidatedSfsUrl,
        auth_key: &ValidatedInternalAuthKey,
    ) -> Result<Self, Report> {
        let client = StaticFileServiceClient::try_new_without_redirects(
            auth_key.expose().to_owned(),
            sfs_url.as_str().to_owned(),
        )
        .map_err(|_| report!("failed to initialize Static File Service HTTP client"))?;

        Ok(Self { client })
    }
}

impl SfsDeleter for HttpSfsDeleter {
    async fn bulk_delete(&self, uuids: &[Uuid]) -> Result<Vec<BulkDeleteItem>, Report> {
        let file_ids: Vec<String> = uuids.iter().map(|id| id.hyphenated().to_string()).collect();

        let response = self
            .client
            .bulk_delete_files(file_ids)
            .await
            .map_err(sanitize_sfs_bulk_error)?;

        let mut items = Vec::with_capacity(response.results.len());
        for entry in response.results {
            let Ok(file_id) = Uuid::parse_str(&entry.file_id) else {
                tracing::warn!("ignoring non-UUID file_id returned by SFS bulk delete response");
                continue;
            };

            let outcome = if entry.success {
                SfsItemOutcome::Deleted
            } else if let Some(error) = entry.error {
                if is_not_found_error_text(&error) {
                    SfsItemOutcome::AlreadyDeleted
                } else {
                    SfsItemOutcome::Failed(error)
                }
            } else {
                SfsItemOutcome::Failed("unknown SFS bulk delete error".to_owned())
            };

            items.push(BulkDeleteItem { file_id, outcome });
        }

        Ok(items)
    }

    async fn delete_one(&self, uuid: Uuid) -> SfsItemOutcome {
        let id_str = uuid.hyphenated().to_string();
        match self.client.delete_file(&id_str).await {
            Ok(_) => SfsItemOutcome::Deleted,
            Err(error) => classify_single_sfs_error(&error),
        }
    }
}

fn is_not_found_error_text(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("not found") || lower.contains("404")
}

fn sanitize_sfs_bulk_error(error: anyhow::Error) -> Report {
    if let Some(status) = error
        .downcast_ref::<reqwest::Error>()
        .and_then(reqwest::Error::status)
    {
        return report!("SFS bulk delete failed with HTTP {status}");
    }
    report!("SFS bulk delete request failed")
}

fn classify_single_sfs_error(error: &anyhow::Error) -> SfsItemOutcome {
    if let Some(status) = error
        .downcast_ref::<reqwest::Error>()
        .and_then(reqwest::Error::status)
    {
        if status == reqwest::StatusCode::NOT_FOUND {
            return SfsItemOutcome::AlreadyDeleted;
        }
        return SfsItemOutcome::Failed(format!("HTTP {status}"));
    }

    if error.to_string().contains("404") {
        return SfsItemOutcome::AlreadyDeleted;
    }

    SfsItemOutcome::Failed("SFS delete request failed".to_owned())
}

/// Tracing subscriber emitting only `cleanup_unused_sfs` diagnostics to stderr.
pub(crate) fn subscriber(
    operator_filter: EnvFilter,
    diagnostics: impl for<'a> MakeWriter<'a> + Send + Sync + 'static,
) -> impl Subscriber + Send + Sync {
    // Restrict targets independently of RUST_LOG so transport/DB/HTTP crates cannot
    // emit credentials, auth headers, or URLs even under RUST_LOG=trace.
    let cli_target = filter_fn(|metadata| {
        let target = metadata.target();
        target == "cleanup_unused_sfs" || target.starts_with("cleanup_unused_sfs::")
    });

    tracing_subscriber::registry().with(
        tracing_subscriber::fmt::layer()
            .with_writer(diagnostics)
            .with_span_events(FmtSpan::CLOSE)
            .with_filter(operator_filter)
            .with_filter(cli_target),
    )
}
