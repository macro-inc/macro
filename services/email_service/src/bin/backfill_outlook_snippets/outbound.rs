#[cfg(test)]
mod test;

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
    BackfillMode, Concurrency, OutlookSnippetStore, SnippetUpdate, SslMode, StoredMessage,
    TargetRefusal, ValidatedPostgresTarget,
};

const APPLICATION_NAME: &str = "backfill_outlook_snippets";
const LOCK_TIMEOUT: &str = "5s";
const STATEMENT_TIMEOUT: &str = "30s";

/// Raw environment values loaded once via `macro_env_var`.
#[derive(Default)]
pub(crate) struct RawEnvConfig {
    pub(crate) environment: Option<String>,
    pub(crate) database_url: Option<String>,
    pub(crate) link_ids: Option<String>,
    pub(crate) concurrency: Option<String>,
}

impl RawEnvConfig {
    pub(crate) fn load_from_env() -> Result<Self, TargetRefusal> {
        Ok(Self {
            environment: read_optional_env_var("ENVIRONMENT")?,
            database_url: read_optional_env_var("DATABASE_URL")?,
            link_ids: read_optional_env_var("LINK_IDS")?,
            concurrency: read_optional_env_var("CONCURRENCY")?,
        })
    }
}

fn read_optional_env_var(name: &'static str) -> Result<Option<String>, TargetRefusal> {
    macro_env_var::optional_read_env_var(name).map_err(|_| TargetRefusal::NonUtf8EnvVar { name })
}

/// Build `PgConnectOptions` explicitly without reading `.pgpass` or reparsing raw URLs.
///
/// Every query is bounded by one link page; timeouts keep updates from queueing behind long locks,
/// and dry-run mode additionally marks every session transaction read-only.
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

    let mut session_options = vec![
        ("lock_timeout", LOCK_TIMEOUT),
        ("statement_timeout", STATEMENT_TIMEOUT),
    ];
    if mode == BackfillMode::DryRun {
        session_options.push(("default_transaction_read_only", "on"));
    }

    let mut options = PgConnectOptions::new_without_pgpass()
        .host(target.host())
        .port(target.port())
        .database(target.database())
        .ssl_mode(ssl_mode)
        .application_name(APPLICATION_NAME)
        .options(session_options);

    if let Some(username) = target.username() {
        options = options.username(username);
    }

    if let Some(password) = target.password() {
        options = options.password(password);
    }

    options
}

/// Convert `sqlx::Error` to a sanitized error summary that never echoes credentials,
/// email bodies, or message snippets.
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

/// PostgreSQL adapter implementing [`OutlookSnippetStore`].
pub(crate) struct PgOutlookSnippetStore {
    pool: PgPool,
}

impl PgOutlookSnippetStore {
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

impl OutlookSnippetStore for PgOutlookSnippetStore {
    async fn list_outlook_links(&self, requested: Option<&[Uuid]>) -> Result<Vec<Uuid>, Report> {
        sqlx::query_scalar!(
            "SELECT id FROM email_links WHERE provider = 'OUTLOOK' AND ($1::uuid[] IS NULL OR id = ANY($1)) ORDER BY id",
            requested
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|err| sanitize_sqlx_error("listing Outlook links", &err))
    }

    async fn fetch_message_page(
        &self,
        link_id: Uuid,
        after_provider_id: &str,
        limit: i64,
    ) -> Result<Vec<StoredMessage>, Report> {
        let rows = sqlx::query!(
            r#"
            SELECT id, provider_id AS "provider_id!", subject, body_html_sanitized, body_text, snippet
            FROM email_messages
            WHERE link_id = $1 AND provider_id > $2
            ORDER BY provider_id
            LIMIT $3
            "#,
            link_id,
            after_provider_id,
            limit
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|err| sanitize_sqlx_error("reading Outlook messages", &err))?;

        Ok(rows
            .into_iter()
            .map(|row| StoredMessage {
                id: row.id,
                provider_id: row.provider_id,
                subject: row.subject,
                body_html_sanitized: row.body_html_sanitized,
                body_text: row.body_text,
                snippet: row.snippet,
            })
            .collect())
    }

    async fn apply_snippet_updates(&self, updates: &[SnippetUpdate]) -> Result<u64, Report> {
        let mut ids = Vec::with_capacity(updates.len());
        let mut stored = Vec::with_capacity(updates.len());
        let mut snippets = Vec::with_capacity(updates.len());

        for update in updates {
            ids.push(update.message_id);
            stored.push(update.previous_snippet.clone());
            snippets.push(update.new_snippet.clone());
        }

        // The stored-snippet guard skips rows ingest rewrote since the read.
        let result = sqlx::query!(
            r#"
                UPDATE email_messages m SET snippet = v.snippet
                FROM UNNEST($1::uuid[], $2::text[], $3::text[]) AS v(id, stored, snippet)
                WHERE m.id = v.id AND m.snippet IS NOT DISTINCT FROM v.stored
                "#,
            &ids,
            &stored as &[Option<String>],
            &snippets
        )
        .execute(&self.pool)
        .await
        .map_err(|err| sanitize_sqlx_error("updating Outlook snippets", &err))?;

        Ok(result.rows_affected())
    }
}

/// Tracing subscriber emitting only Outlook snippet backfill diagnostics to stderr.
pub(crate) fn subscriber(
    operator_filter: EnvFilter,
    diagnostics: impl for<'a> MakeWriter<'a> + Send + Sync + 'static,
) -> impl Subscriber + Send + Sync {
    // Restrict targets independently of RUST_LOG so sqlx and other dependency crates
    // cannot emit credentials, URLs, or email body/snippet data even under RUST_LOG=trace.
    let allowed_targets = filter_fn(|metadata| {
        let target = metadata.target();
        target == "backfill_outlook_snippets" || target.starts_with("backfill_outlook_snippets::")
    });

    tracing_subscriber::registry().with(
        tracing_subscriber::fmt::layer()
            .with_writer(diagnostics)
            .with_span_events(FmtSpan::CLOSE)
            .with_filter(operator_filter)
            .with_filter(allowed_targets),
    )
}
