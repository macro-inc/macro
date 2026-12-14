#[cfg(test)]
mod test;

use std::fmt;
use std::future::Future;
use std::time::Duration;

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
    LinkScope, MessageHtmlUpdate, MessageRow, Mode, ReverseSfsStore, SfsMapping, SslMode,
    TargetRefusal, ValidatedPostgresTarget,
};

const APPLICATION_NAME: &str = "reverse_sfs_mappings";
const QUERY_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_RETRIES: usize = 10;

/// Raw environment values loaded once via `macro_env_var` with redacted `Debug`.
#[derive(Default)]
pub(crate) struct RawEnvConfig {
    pub(crate) environment: Option<String>,
    pub(crate) database_url: Option<String>,
    pub(crate) link_ids: Option<String>,
    pub(crate) batch_size: Option<String>,
    pub(crate) offset: Option<String>,
}

impl fmt::Debug for RawEnvConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RawEnvConfig")
            .field("environment", &self.environment)
            .field("has_database_url", &self.database_url.is_some())
            .field("has_link_ids", &self.link_ids.is_some())
            .field("batch_size", &self.batch_size)
            .field("offset", &self.offset)
            .finish()
    }
}

impl RawEnvConfig {
    pub(crate) fn load_from_env() -> Result<Self, TargetRefusal> {
        Ok(Self {
            environment: read_optional_env_var("ENVIRONMENT")?,
            database_url: read_optional_env_var("DATABASE_URL")?,
            link_ids: read_optional_env_var("LINK_IDS")?,
            batch_size: read_optional_env_var("BATCH_SIZE")?,
            offset: read_optional_env_var("OFFSET")?,
        })
    }
}

fn read_optional_env_var(name: &'static str) -> Result<Option<String>, TargetRefusal> {
    macro_env_var::optional_read_env_var(name).map_err(|_| TargetRefusal::NonUtf8EnvVar { name })
}

/// Build `PgConnectOptions` explicitly without reading `.pgpass` or reparsing raw URLs.
///
/// In `Mode::DryRun`, configures PostgreSQL with `default_transaction_read_only=on`.
pub(crate) fn build_postgres_options(
    target: &ValidatedPostgresTarget,
    mode: Mode,
) -> PgConnectOptions {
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

    if mode == Mode::DryRun {
        options = options.options([("default_transaction_read_only", "on")]);
    }

    if let Some(username) = target.username() {
        options = options.username(username);
    }

    if let Some(password) = target.password() {
        options = options.password(password);
    }

    options
}

#[derive(FromRow)]
struct DbMessageRow {
    id: Uuid,
    body_html_sanitized: Option<String>,
}

#[derive(FromRow)]
struct DbSfsMapping {
    source: String,
    destination: String,
}

/// PostgreSQL adapter implementing [`ReverseSfsStore`].
pub(crate) struct PgReverseSfsStore {
    pool: PgPool,
    mode: Mode,
}

impl PgReverseSfsStore {
    pub(crate) async fn connect(
        target: &ValidatedPostgresTarget,
        mode: Mode,
    ) -> Result<Self, Report> {
        let options = build_postgres_options(target, mode);
        let pool = PgPoolOptions::new()
            .min_connections(2)
            .max_connections(10)
            .connect_with(options)
            .await
            .map_err(|_| {
                report!(
                    "could not connect to PostgreSQL at {}",
                    target.sanitized_display()
                )
            })?;

        Ok(Self { pool, mode })
    }
}

async fn retry_with_timeout<F, Fut, T>(label: &'static str, f: F) -> Result<T, Report>
where
    F: Fn() -> Fut,
    Fut: Future<Output = Result<T, Report>>,
{
    for attempt in 1..=MAX_RETRIES {
        match tokio::time::timeout(QUERY_TIMEOUT, f()).await {
            Ok(Ok(result)) => return Ok(result),
            Ok(Err(error)) => {
                tracing::warn!(
                    operation = label,
                    attempt,
                    max_retries = MAX_RETRIES,
                    "database operation failed"
                );
                if attempt == MAX_RETRIES {
                    return Err(error);
                }
            }
            Err(_) => {
                tracing::warn!(
                    operation = label,
                    attempt,
                    max_retries = MAX_RETRIES,
                    timeout_secs = QUERY_TIMEOUT.as_secs(),
                    "database operation timed out"
                );
                if attempt == MAX_RETRIES {
                    return Err(report!("{label} timed out after {MAX_RETRIES} attempts"));
                }
            }
        }
    }

    Err(report!("{label} failed after {MAX_RETRIES} attempts"))
}

impl ReverseSfsStore for PgReverseSfsStore {
    #[expect(
        clippy::disallowed_methods,
        reason = "reverse_sfs_mappings has no email_sfs_mappings_outbound helper and no offline sqlx::query! cache entry"
    )]
    async fn count_messages(&self, scope: &LinkScope) -> Result<usize, Report> {
        let count: i64 = match scope {
            LinkScope::Links(link_ids) => sqlx::query_scalar(
                "SELECT COUNT(*) FROM public.email_messages WHERE link_id = ANY($1) AND body_html_sanitized IS NOT NULL",
            )
            .bind(link_ids)
            .fetch_one(&self.pool)
            .await
            .map_err(|_| report!("failed to count email_messages for selected link IDs"))?,
            LinkScope::AllLinks => sqlx::query_scalar(
                "SELECT COUNT(*) FROM public.email_messages WHERE body_html_sanitized IS NOT NULL",
            )
            .fetch_one(&self.pool)
            .await
            .map_err(|_| report!("failed to count email_messages"))?,
        };

        Ok(usize::try_from(count).unwrap_or(0))
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "reverse_sfs_mappings has no email_sfs_mappings_outbound helper and no offline sqlx::query! cache entry"
    )]
    async fn fetch_message_ids_for_link(&self, link_id: Uuid) -> Result<Vec<Uuid>, Report> {
        sqlx::query_scalar(
            "SELECT id FROM public.email_messages WHERE link_id = $1 AND body_html_sanitized IS NOT NULL",
        )
        .bind(link_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|_| report!("failed to fetch email_messages IDs for link {link_id}"))
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "reverse_sfs_mappings has no email_sfs_mappings_outbound helper and no offline sqlx::query! cache entry"
    )]
    async fn fetch_all_message_ids(&self) -> Result<Vec<Uuid>, Report> {
        sqlx::query_scalar(
            "SELECT id FROM public.email_messages WHERE body_html_sanitized IS NOT NULL",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|_| report!("failed to fetch all email_messages IDs"))
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "reverse_sfs_mappings has no email_sfs_mappings_outbound helper and no offline sqlx::query! cache entry"
    )]
    async fn fetch_messages_by_ids(&self, ids: &[Uuid]) -> Result<Vec<MessageRow>, Report> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }

        retry_with_timeout("fetch_messages_by_ids", || async {
            let rows = sqlx::query_as::<_, DbMessageRow>(
                "SELECT id, body_html_sanitized FROM public.email_messages WHERE id = ANY($1)",
            )
            .bind(ids)
            .fetch_all(&self.pool)
            .await
            .map_err(|_| report!("failed to fetch email_messages batch"))?;

            Ok(rows
                .into_iter()
                .map(|row| MessageRow {
                    id: row.id,
                    body_html_sanitized: row.body_html_sanitized,
                })
                .collect())
        })
        .await
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "reverse_sfs_mappings has no email_sfs_mappings_outbound helper and no offline sqlx::query! cache entry"
    )]
    async fn lookup_source_urls_bulk(
        &self,
        destination_urls: &[String],
    ) -> Result<Vec<SfsMapping>, Report> {
        if destination_urls.is_empty() {
            return Ok(Vec::new());
        }

        retry_with_timeout("lookup_source_urls_bulk", || async {
            let rows = sqlx::query_as::<_, DbSfsMapping>(
                "SELECT source, destination FROM public.email_sfs_mappings WHERE destination = ANY($1)",
            )
            .bind(destination_urls)
            .fetch_all(&self.pool)
            .await
            .map_err(|_| report!("failed to look up email_sfs_mappings batch"))?;

            Ok(rows
                .into_iter()
                .map(|row| SfsMapping {
                    source: row.source,
                    destination: row.destination,
                })
                .collect())
        })
        .await
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "reverse_sfs_mappings has no email_sfs_mappings_outbound helper and no offline sqlx::query! cache entry"
    )]
    async fn bulk_update_message_html(&self, updates: &[MessageHtmlUpdate]) -> Result<u64, Report> {
        if self.mode == Mode::DryRun {
            return Err(report!("refusing to update email_messages in dry-run mode"));
        }

        if updates.is_empty() {
            return Ok(0);
        }

        let ids: Vec<Uuid> = updates.iter().map(|update| update.id).collect();
        let htmls: Vec<&str> = updates
            .iter()
            .map(|update| update.body_html_sanitized.as_str())
            .collect();

        retry_with_timeout("bulk_update_message_html", || async {
            let result = sqlx::query(
                "UPDATE public.email_messages AS m
                SET body_html_sanitized = v.new_html
                FROM unnest($1::uuid[], $2::text[]) AS v(id, new_html)
                WHERE m.id = v.id",
            )
            .bind(&ids)
            .bind(&htmls)
            .execute(&self.pool)
            .await
            .map_err(|_| report!("failed to bulk update email_messages HTML bodies"))?;

            Ok(result.rows_affected())
        })
        .await
    }
}

/// Tracing subscriber emitting only `reverse_sfs_mappings` diagnostics to stderr.
pub(crate) fn subscriber(
    operator_filter: EnvFilter,
    diagnostics: impl for<'a> MakeWriter<'a> + Send + Sync + 'static,
) -> impl Subscriber + Send + Sync {
    // Restrict targets independently of RUST_LOG so transport/DB crates cannot
    // emit credentials, raw URLs, or HTML message bodies even under RUST_LOG=trace.
    let cli_target = filter_fn(|metadata| {
        let target = metadata.target();
        target == "reverse_sfs_mappings" || target.starts_with("reverse_sfs_mappings::")
    });

    tracing_subscriber::registry().with(
        tracing_subscriber::fmt::layer()
            .with_writer(diagnostics)
            .with_span_events(FmtSpan::CLOSE)
            .with_filter(operator_filter)
            .with_filter(cli_target),
    )
}
