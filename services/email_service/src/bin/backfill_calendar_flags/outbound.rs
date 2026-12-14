#[cfg(test)]
mod test;

use std::fmt;
use std::time::Duration;

use macro_user_id::user_id::MacroUserIdStr;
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
    BackfillMode, CalendarFlagBackfillStore, Concurrency, SslMode, TargetRefusal,
    ValidatedPostgresTarget,
};

const APPLICATION_NAME: &str = "backfill_calendar_flags";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// Raw environment values loaded once via `macro_env_var` with redacted `Debug`.
#[derive(Default)]
pub(crate) struct RawEnvConfig {
    pub(crate) environment: Option<String>,
    pub(crate) database_url: Option<String>,
    pub(crate) macro_ids: Option<String>,
    pub(crate) concurrency: Option<String>,
}

impl fmt::Debug for RawEnvConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RawEnvConfig")
            .field("environment", &self.environment)
            .field("has_database_url", &self.database_url.is_some())
            .field("has_macro_ids", &self.macro_ids.is_some())
            .field("concurrency", &self.concurrency)
            .finish()
    }
}

impl RawEnvConfig {
    pub(crate) fn load_from_env() -> Result<Self, TargetRefusal> {
        Ok(Self {
            environment: read_optional_env_var("ENVIRONMENT")?,
            database_url: read_optional_env_var("DATABASE_URL")?,
            macro_ids: read_optional_env_var("MACRO_IDS")?,
            concurrency: read_optional_env_var("CONCURRENCY")?,
        })
    }
}

fn read_optional_env_var(name: &'static str) -> Result<Option<String>, TargetRefusal> {
    macro_env_var::optional_read_env_var(name).map_err(|_| TargetRefusal::NonUtf8EnvVar { name })
}

/// Build `PgConnectOptions` explicitly without reading `.pgpass` or reparsing raw URLs.
///
/// Dry-run mode marks every session transaction read-only (`default_transaction_read_only=on`).
pub(crate) fn build_postgres_options(
    target: &ValidatedPostgresTarget,
    mode: BackfillMode,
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

    if mode == BackfillMode::DryRun {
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

/// Convert `sqlx::Error` to a sanitized error summary that never echoes credentials,
/// macro IDs, or email addresses.
fn sanitize_sqlx_error(operation: &'static str, error: &sqlx::Error) -> Report {
    match error {
        sqlx::Error::Database(db_err) => match db_err.code() {
            Some(code) => report!("{operation} failed with database error code {code}"),
            None => report!("{operation} failed with database error"),
        },
        sqlx::Error::PoolTimedOut => {
            report!("{operation} timed out waiting for a database connection")
        }
        sqlx::Error::PoolClosed => report!("{operation} failed because the database pool closed"),
        sqlx::Error::Io(_) => report!("{operation} failed with a database I/O error"),
        sqlx::Error::Tls(_) => report!("{operation} failed with a database TLS error"),
        sqlx::Error::Protocol(_) => report!("{operation} failed with a database protocol error"),
        _ => report!("{operation} failed with a database error"),
    }
}

/// PostgreSQL adapter implementing [`CalendarFlagBackfillStore`].
pub(crate) struct PgCalendarFlagBackfillStore {
    pool: PgPool,
}

impl PgCalendarFlagBackfillStore {
    pub(crate) async fn connect(
        target: &ValidatedPostgresTarget,
        concurrency: Concurrency,
        mode: BackfillMode,
    ) -> Result<Self, Report> {
        let options = build_postgres_options(target, mode);
        let max_connections = u32::try_from(concurrency.get()).unwrap_or(u32::MAX);
        let pool = PgPoolOptions::new()
            .min_connections(1)
            .max_connections(max_connections)
            .acquire_timeout(CONNECT_TIMEOUT)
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

impl CalendarFlagBackfillStore for PgCalendarFlagBackfillStore {
    /// Every macro ID that owns at least one email link. Connected secondary
    /// mailboxes carry their own `macro_id` row in `email_links`, so iterating these
    /// covers every link exactly once.
    async fn list_all_macro_ids(&self) -> Result<Vec<MacroUserIdStr<'static>>, Report> {
        let raw_ids =
            sqlx::query_scalar!("SELECT DISTINCT macro_id FROM email_links ORDER BY macro_id")
                .fetch_all(&self.pool)
                .await
                .map_err(|err| sanitize_sqlx_error("listing email_links macro IDs", &err))?;

        raw_ids
            .into_iter()
            .map(|raw| {
                MacroUserIdStr::try_from(raw)
                    .map_err(|_| report!("email_links contains an invalid macro user ID"))
            })
            .collect()
    }

    async fn list_link_ids_for_macro_id(
        &self,
        macro_id: &MacroUserIdStr<'_>,
    ) -> Result<Vec<Uuid>, Report> {
        sqlx::query_scalar!(
            "SELECT id FROM email_links WHERE macro_id = $1",
            macro_id.as_ref()
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|err| sanitize_sqlx_error("listing email links for user", &err))
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "backfill_calendar_flags dry-run count query has no email_threads_outbound helper and no offline sqlx::query! cache entry"
    )]
    async fn count_unflagged_calendar_threads(&self, link_id: Uuid) -> Result<u64, Report> {
        // Mirrors the exact predicate of the execute UPDATE query without writing.
        let count = sqlx::query_scalar::<_, i64>(
            r#"
            SELECT COUNT(*)
            FROM email_threads t
            JOIN (
                SELECT DISTINCT m.thread_id
                FROM email_messages m
                JOIN email_attachments a ON a.message_id = m.id
                WHERE m.link_id = $1
                  AND (a.filename ILIKE '%.ics'
                       OR a.mime_type = 'text/calendar'
                       OR a.mime_type = 'application/ics')
            ) cal ON t.id = cal.thread_id
            WHERE NOT t.has_calendar_attachment
            "#,
        )
        .bind(link_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|err| sanitize_sqlx_error("counting unflagged calendar threads", &err))?;

        Ok(u64::try_from(count).unwrap_or(0))
    }

    async fn flag_calendar_threads(&self, link_id: Uuid) -> Result<u64, Report> {
        // Mirrors the CalendarOnly predicate in the email crate's dynamic query
        // builder. Saved invitations set the flag when they are stored.
        let flagged = sqlx::query!(
            r#"
            UPDATE email_threads t
            SET has_calendar_attachment = true
            FROM (
                SELECT DISTINCT m.thread_id
                FROM email_messages m
                JOIN email_attachments a ON a.message_id = m.id
                WHERE m.link_id = $1
                  AND (a.filename ILIKE '%.ics'
                       OR a.mime_type = 'text/calendar'
                       OR a.mime_type = 'application/ics')
            ) cal
            WHERE t.id = cal.thread_id
              AND NOT t.has_calendar_attachment
            "#,
            link_id
        )
        .execute(&self.pool)
        .await
        .map_err(|err| sanitize_sqlx_error("flagging calendar attachment threads", &err))?
        .rows_affected();

        Ok(flagged)
    }
}

/// Tracing subscriber emitting only `backfill_calendar_flags` diagnostics to stderr.
pub(crate) fn subscriber(
    operator_filter: EnvFilter,
    diagnostics: impl for<'a> MakeWriter<'a> + Send + Sync + 'static,
) -> impl Subscriber + Send + Sync {
    // Restrict targets independently of RUST_LOG so sqlx and other dependency crates
    // cannot emit credentials, URLs, macro IDs, or email addresses even under RUST_LOG=trace.
    let allowed_targets = filter_fn(|metadata| {
        let target = metadata.target();
        target == "backfill_calendar_flags" || target.starts_with("backfill_calendar_flags::")
    });

    tracing_subscriber::registry().with(
        tracing_subscriber::fmt::layer()
            .with_writer(diagnostics)
            .with_span_events(FmtSpan::CLOSE)
            .with_filter(operator_filter)
            .with_filter(allowed_targets),
    )
}
