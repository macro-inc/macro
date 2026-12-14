#[cfg(test)]
mod test;

use std::fmt;
use std::time::Duration;

use email_threads_core::attachments::{
    DOCUMENT_MIME_PREFIXES, IMAGE_MIME_PREFIXES, LinkFlagBackfill, PDF_MIME_PREFIXES,
};
use email_threads_outbound::update::{
    backfill_attachment_kind_flags_in_blocks, backfill_link_attachment_kind_flags,
    email_attachments_block_count,
};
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
    AttachmentFlagBackfillStore, BackfillMode, BlockBatchCounts, BlockBatchError, BlockNumber,
    Concurrency, LinkBackfillOutcome, SslMode, TargetRefusal, ValidatedPostgresTarget,
};

const APPLICATION_NAME: &str = "backfill_attachment_flags";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const STATEMENT_TIMEOUT_SQLSTATE: &str = "57014";

/// Raw environment values loaded once via `macro_env_var` with redacted `Debug`.
#[derive(Default)]
pub(crate) struct RawEnvConfig {
    pub(crate) environment: Option<String>,
    pub(crate) database_url: Option<String>,
    pub(crate) macro_ids: Option<String>,
    pub(crate) concurrency: Option<String>,
    pub(crate) start_block: Option<String>,
    pub(crate) end_block: Option<String>,
    pub(crate) blocks_per_batch: Option<String>,
    pub(crate) pause_ms: Option<String>,
}

impl fmt::Debug for RawEnvConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RawEnvConfig")
            .field("environment", &self.environment)
            .field("has_database_url", &self.database_url.is_some())
            .field("has_macro_ids", &self.macro_ids.is_some())
            .field("concurrency", &self.concurrency)
            .field("start_block", &self.start_block)
            .field("end_block", &self.end_block)
            .field("blocks_per_batch", &self.blocks_per_batch)
            .field("pause_ms", &self.pause_ms)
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
            start_block: read_optional_env_var("START_BLOCK")?,
            end_block: read_optional_env_var("END_BLOCK")?,
            blocks_per_batch: read_optional_env_var("BLOCKS_PER_BATCH")?,
            pause_ms: read_optional_env_var("PAUSE_MS")?,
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

/// Escape literal MIME prefixes into PostgreSQL `LIKE` prefix patterns.
fn like_prefixes(prefixes: &[&str]) -> Vec<String> {
    prefixes
        .iter()
        .map(|prefix| {
            let escaped = prefix
                .replace('\\', r"\\")
                .replace('%', r"\%")
                .replace('_', r"\_");
            format!("{escaped}%")
        })
        .collect()
}

fn is_statement_timeout_sqlx(error: &sqlx::Error) -> bool {
    error
        .as_database_error()
        .and_then(|database| database.code())
        .is_some_and(|code| code == STATEMENT_TIMEOUT_SQLSTATE)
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

fn classify_sqlx_batch_error(operation: &'static str, error: &sqlx::Error) -> BlockBatchError {
    let sanitized = sanitize_sqlx_error(operation, error);
    if is_statement_timeout_sqlx(error) {
        BlockBatchError::StatementTimeout(sanitized)
    } else {
        BlockBatchError::Retryable(sanitized)
    }
}

fn find_sqlx_error(error: &anyhow::Error) -> Option<&sqlx::Error> {
    error
        .chain()
        .find_map(|cause| cause.downcast_ref::<sqlx::Error>())
}

fn sanitize_anyhow_error(operation: &'static str, error: &anyhow::Error) -> Report {
    match find_sqlx_error(error) {
        Some(sqlx_err) => sanitize_sqlx_error(operation, sqlx_err),
        None => report!("{operation} failed"),
    }
}

fn classify_anyhow_batch_error(operation: &'static str, error: &anyhow::Error) -> BlockBatchError {
    match find_sqlx_error(error) {
        Some(sqlx_err) => classify_sqlx_batch_error(operation, sqlx_err),
        None => BlockBatchError::Retryable(report!("{operation} failed")),
    }
}

/// PostgreSQL adapter implementing [`AttachmentFlagBackfillStore`].
pub(crate) struct PgAttachmentFlagBackfillStore {
    pool: PgPool,
}

impl PgAttachmentFlagBackfillStore {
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

impl AttachmentFlagBackfillStore for PgAttachmentFlagBackfillStore {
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
        reason = "backfill_attachment_flags dry-run link count query has no email_threads_outbound helper and no offline sqlx::query! cache entry"
    )]
    async fn count_unflagged_link_attachment_threads(
        &self,
        link_id: Uuid,
        max_threads: i64,
    ) -> Result<LinkBackfillOutcome, Report> {
        let mut tx =
            self.pool.begin().await.map_err(|err| {
                sanitize_sqlx_error("starting dry-run link count transaction", &err)
            })?;
        sqlx::query!("SET LOCAL statement_timeout = '5min'")
            .execute(&mut *tx)
            .await
            .map_err(|err| sanitize_sqlx_error("setting link dry-run statement timeout", &err))?;

        let threads = sqlx::query_scalar!(
            r#"
        SELECT count(*) AS "threads!"
        FROM (SELECT 1 FROM email_threads WHERE link_id = $1 LIMIT $2) capped
        "#,
            link_id,
            max_threads + 1,
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(|err| sanitize_sqlx_error("checking mailbox thread cap", &err))?;

        if threads > max_threads {
            return Ok(LinkBackfillOutcome::TooManyThreads);
        }

        // Mirrors the exact plan shape and predicate of `backfill_link_attachment_kind_flags`
        // without updating any rows.
        let count = sqlx::query_scalar::<_, i64>(
            r#"
            SELECT COUNT(*)
            FROM email_threads t
            JOIN (
                SELECT
                    m.thread_id,
                    COALESCE(bool_or(per_message.has_pdf), false) AS has_pdf,
                    COALESCE(bool_or(per_message.has_image), false) AS has_image,
                    COALESCE(bool_or(per_message.has_document), false) AS has_document
                FROM (SELECT id, thread_id FROM email_messages WHERE link_id = $1 OFFSET 0) m
                CROSS JOIN LATERAL (
                    SELECT
                        bool_or(a.mime_type LIKE ANY($2::text[])) AS has_pdf,
                        bool_or(a.mime_type LIKE ANY($3::text[])) AS has_image,
                        bool_or(a.mime_type LIKE ANY($4::text[])) AS has_document
                    FROM email_attachments a
                    WHERE a.message_id = m.id
                ) per_message
                GROUP BY m.thread_id
            ) kinds ON t.id = kinds.thread_id
            WHERE (kinds.has_pdf AND NOT t.has_pdf_attachment)
               OR (kinds.has_image AND NOT t.has_image_attachment)
               OR (kinds.has_document AND NOT t.has_document_attachment)
            "#,
        )
        .bind(link_id)
        .bind(like_prefixes(PDF_MIME_PREFIXES))
        .bind(like_prefixes(IMAGE_MIME_PREFIXES))
        .bind(like_prefixes(DOCUMENT_MIME_PREFIXES))
        .fetch_one(&mut *tx)
        .await
        .map_err(|err| {
            sanitize_sqlx_error("counting unflagged attachment threads for link", &err)
        })?;

        tx.commit()
            .await
            .map_err(|err| sanitize_sqlx_error("finishing dry-run link count transaction", &err))?;

        Ok(LinkBackfillOutcome::Count(
            u64::try_from(count).unwrap_or(0),
        ))
    }

    async fn flag_link_attachment_threads(
        &self,
        link_id: Uuid,
        max_threads: i64,
    ) -> Result<LinkBackfillOutcome, Report> {
        let outcome = backfill_link_attachment_kind_flags(&self.pool, link_id, max_threads)
            .await
            .map_err(|err| sanitize_anyhow_error("flagging attachment threads for link", &err))?;

        Ok(match outcome {
            LinkFlagBackfill::Flagged(flagged) => LinkBackfillOutcome::Count(flagged),
            LinkFlagBackfill::TooManyThreads => LinkBackfillOutcome::TooManyThreads,
        })
    }

    async fn email_attachments_block_count(&self) -> Result<BlockNumber, Report> {
        let blocks = email_attachments_block_count(&self.pool)
            .await
            .map_err(|err| sanitize_anyhow_error("reading email_attachments block count", &err))?;

        BlockNumber::try_from_i64(blocks)
            .map_err(|_| report!("email_attachments block count returned a negative value"))
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "backfill_attachment_flags dry-run block count query has no email_threads_outbound helper and no offline sqlx::query! cache entry"
    )]
    async fn count_unflagged_attachment_threads_in_blocks(
        &self,
        first_block: BlockNumber,
        end_block: BlockNumber,
    ) -> Result<u64, BlockBatchError> {
        let mut tx = self.pool.begin().await.map_err(|err| {
            classify_sqlx_batch_error("starting dry-run block count transaction", &err)
        })?;
        sqlx::query!("SET LOCAL statement_timeout = '30s'")
            .execute(&mut *tx)
            .await
            .map_err(|err| {
                classify_sqlx_batch_error("setting block dry-run statement timeout", &err)
            })?;

        let pdf = like_prefixes(PDF_MIME_PREFIXES);
        let image = like_prefixes(IMAGE_MIME_PREFIXES);
        let document = like_prefixes(DOCUMENT_MIME_PREFIXES);
        let mut any_kind = Vec::with_capacity(pdf.len() + image.len() + document.len());
        any_kind.extend(pdf.iter().cloned());
        any_kind.extend(image.iter().cloned());
        any_kind.extend(document.iter().cloned());

        // Mirrors the exact `page`, `kinds`, and `wanted` CTEs of
        // `backfill_attachment_kind_flags_in_blocks` without locking or updating any rows.
        let count = sqlx::query_scalar::<_, i64>(
            r#"
            WITH page AS MATERIALIZED (
                SELECT
                    a.message_id,
                    a.mime_type LIKE ANY($3::text[]) AS pdf,
                    a.mime_type LIKE ANY($4::text[]) AS image,
                    a.mime_type LIKE ANY($5::text[]) AS document
                FROM email_attachments a
                WHERE a.ctid >= $1::text::tid
                  AND a.ctid < $2::text::tid
                  AND a.mime_type LIKE ANY($6::text[])
            ), kinds AS MATERIALIZED (
                SELECT
                    m.thread_id,
                    bool_or(page.pdf) AS has_pdf,
                    bool_or(page.image) AS has_image,
                    bool_or(page.document) AS has_document
                FROM page
                JOIN email_messages m ON m.id = page.message_id
                GROUP BY m.thread_id
            ), wanted AS MATERIALIZED (
                SELECT t.id
                FROM kinds
                JOIN email_threads t ON t.id = kinds.thread_id
                WHERE (kinds.has_pdf AND NOT t.has_pdf_attachment)
                   OR (kinds.has_image AND NOT t.has_image_attachment)
                   OR (kinds.has_document AND NOT t.has_document_attachment)
            )
            SELECT count(*) FROM wanted
            "#,
        )
        .bind(format!("({},0)", first_block.get()))
        .bind(format!("({},0)", end_block.get()))
        .bind(&pdf)
        .bind(&image)
        .bind(&document)
        .bind(&any_kind)
        .fetch_one(&mut *tx)
        .await
        .map_err(|err| {
            classify_sqlx_batch_error("counting unflagged attachment threads in blocks", &err)
        })?;

        tx.commit().await.map_err(|err| {
            classify_sqlx_batch_error("finishing dry-run block count transaction", &err)
        })?;

        Ok(u64::try_from(count).unwrap_or(0))
    }

    async fn flag_attachment_threads_in_blocks(
        &self,
        first_block: BlockNumber,
        end_block: BlockNumber,
    ) -> Result<BlockBatchCounts, BlockBatchError> {
        let batch = backfill_attachment_kind_flags_in_blocks(
            &self.pool,
            first_block.get(),
            end_block.get(),
        )
        .await
        .map_err(|err| {
            classify_anyhow_batch_error("backfilling attachment flags in blocks", &err)
        })?;

        Ok(BlockBatchCounts {
            missing: u64::try_from(batch.missing).unwrap_or(0),
            flagged: u64::try_from(batch.flagged).unwrap_or(0),
        })
    }

    async fn sleep(&self, duration: Duration) {
        if !duration.is_zero() {
            tokio::time::sleep(duration).await;
        }
    }
}

/// Tracing subscriber emitting only `backfill_attachment_flags` diagnostics to stderr.
pub(crate) fn subscriber(
    operator_filter: EnvFilter,
    diagnostics: impl for<'a> MakeWriter<'a> + Send + Sync + 'static,
) -> impl Subscriber + Send + Sync {
    // Restrict targets independently of RUST_LOG so sqlx and other dependency crates
    // cannot emit credentials, URLs, macro IDs, or email addresses even under RUST_LOG=trace.
    let allowed_targets = filter_fn(|metadata| {
        let target = metadata.target();
        target == "backfill_attachment_flags" || target.starts_with("backfill_attachment_flags::")
    });

    tracing_subscriber::registry().with(
        tracing_subscriber::fmt::layer()
            .with_writer(diagnostics)
            .with_span_events(FmtSpan::CLOSE)
            .with_filter(operator_filter)
            .with_filter(allowed_targets),
    )
}
