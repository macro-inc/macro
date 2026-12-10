#[cfg(test)]
mod test;

use std::time::Duration;

use macro_user_id::user_id::MacroUserIdStr;
use rootcause::{Report, report};
use sqlx::{
    PgPool, Postgres, Transaction,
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
    BackfillMode, Concurrency, FullRecomputeResult, SignalBackfillStore, SslMode, TargetRefusal,
    ValidatedPostgresTarget,
};

const APPLICATION_NAME: &str = "backfill_signal_flags";
const ACQUIRE_TIMEOUT: Duration = Duration::from_secs(5);

/// Raw environment values loaded once via `macro_env_var`.
#[derive(Default)]
pub(crate) struct RawEnvConfig {
    pub(crate) environment: Option<String>,
    pub(crate) database_url: Option<String>,
    pub(crate) macro_ids: Option<String>,
    pub(crate) concurrency: Option<String>,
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
/// Dry-run (`Verify`) mode marks every session transaction read-only.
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

    if !mode.is_write() {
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
/// email addresses, macro IDs, or SQL parameters.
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

/// PostgreSQL adapter implementing [`SignalBackfillStore`].
pub(crate) struct PgSignalBackfillStore {
    pool: PgPool,
}

impl PgSignalBackfillStore {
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
            .acquire_timeout(ACQUIRE_TIMEOUT)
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

    async fn set_true_in_tx(
        tx: &mut Transaction<'_, Postgres>,
        link_id: Uuid,
    ) -> Result<u64, Report> {
        // Mirrors sync_thread_signal_flag (email_db_client/threads/update.rs)
        // and the Importance(true) predicate in the dynamic query builder,
        // including the exclusion of Macro's own notification sender ($2).
        let flagged = sqlx::query!(
            r#"
            UPDATE email_threads t
            SET is_signal = true
            FROM (
                SELECT DISTINCT m.thread_id
                FROM email_messages m
                WHERE m.link_id = $1
                  AND NOT EXISTS (
                      SELECT 1 FROM email_message_labels ml
                      JOIN email_labels l ON ml.label_id = l.id
                      WHERE ml.message_id = m.id AND l.name = 'TRASH'
                  )
                  AND NOT EXISTS (
                      SELECT 1 FROM email_contacts sender_c
                      WHERE sender_c.id = m.from_contact_id
                        AND LOWER(SPLIT_PART(sender_c.email_address, '@', 2)) = $2
                  )
                  AND (
                      (
                          EXISTS (
                              SELECT 1
                              FROM email_contacts sender_c
                              JOIN email_filters ef
                                ON ef.link_id = m.link_id
                               AND ef.email_address IS NOT NULL
                               AND LOWER(ef.email_address) = LOWER(sender_c.email_address)
                              WHERE sender_c.id = m.from_contact_id
                                AND ef.is_important = TRUE
                          )
                          OR EXISTS (
                              SELECT 1
                              FROM email_contacts sender_c
                              JOIN email_filters ef
                                ON ef.link_id = m.link_id
                               AND ef.email_domain IS NOT NULL
                               AND LOWER(ef.email_domain) = LOWER(SPLIT_PART(sender_c.email_address, '@', 2))
                              WHERE sender_c.id = m.from_contact_id
                                AND ef.is_important = TRUE
                                AND NOT EXISTS (
                                    SELECT 1 FROM email_filters ef_addr
                                    WHERE ef_addr.link_id = m.link_id
                                      AND ef_addr.email_address IS NOT NULL
                                      AND LOWER(ef_addr.email_address) = LOWER(sender_c.email_address)
                                      AND ef_addr.is_important = FALSE
                                )
                          )
                      )
                      OR (
                          NOT (
                              EXISTS (
                                  SELECT 1
                                  FROM email_contacts sender_c
                                  JOIN email_filters ef
                                    ON ef.link_id = m.link_id
                                   AND ef.email_address IS NOT NULL
                                   AND LOWER(ef.email_address) = LOWER(sender_c.email_address)
                                  WHERE sender_c.id = m.from_contact_id
                                    AND ef.is_important = FALSE
                              )
                              OR EXISTS (
                                  SELECT 1
                                  FROM email_contacts sender_c
                                  JOIN email_filters ef
                                    ON ef.link_id = m.link_id
                                   AND ef.email_domain IS NOT NULL
                                   AND LOWER(ef.email_domain) = LOWER(SPLIT_PART(sender_c.email_address, '@', 2))
                                  WHERE sender_c.id = m.from_contact_id
                                    AND ef.is_important = FALSE
                                    AND NOT EXISTS (
                                        SELECT 1 FROM email_filters ef_addr
                                        WHERE ef_addr.link_id = m.link_id
                                          AND ef_addr.email_address IS NOT NULL
                                          AND LOWER(ef_addr.email_address) = LOWER(sender_c.email_address)
                                          AND ef_addr.is_important = TRUE
                                    )
                              )
                          )
                          AND (
                              m.is_draft = TRUE
                              OR EXISTS (
                                  SELECT 1 FROM email_message_labels ml
                                  JOIN email_labels l ON ml.label_id = l.id
                                  WHERE ml.message_id = m.id
                                    AND l.name IN ('CATEGORY_PERSONAL', 'SENT', 'DRAFT')
                              )
                              OR NOT EXISTS (
                                  SELECT 1 FROM email_message_labels ml
                                  JOIN email_labels l ON ml.label_id = l.id
                                  WHERE ml.message_id = m.id
                                    AND l.name IN ('CATEGORY_UPDATES', 'CATEGORY_PROMOTIONS', 'CATEGORY_SOCIAL', 'CATEGORY_FORUMS')
                              )
                          )
                      )
                  )
            ) sig
            WHERE t.id = sig.thread_id
              AND NOT t.is_signal
            "#,
            link_id,
            email_utils::MACRO_NOTIFICATION_SENDER_DOMAIN,
        )
        .execute(&mut **tx)
        .await
        .map_err(|err| sanitize_sqlx_error("setting signal flags", &err))?
        .rows_affected();

        Ok(flagged)
    }
}

impl SignalBackfillStore for PgSignalBackfillStore {
    async fn list_all_macro_ids(&self) -> Result<Vec<MacroUserIdStr<'static>>, Report> {
        let raw_ids =
            sqlx::query_scalar!("SELECT DISTINCT macro_id FROM email_links ORDER BY macro_id")
                .fetch_all(&self.pool)
                .await
                .map_err(|err| sanitize_sqlx_error("listing macro IDs", &err))?;

        let mut parsed = Vec::with_capacity(raw_ids.len());
        for raw_id in raw_ids {
            let macro_id = MacroUserIdStr::try_from(raw_id)
                .map_err(|_| report!("email_links contains an invalid macro user ID"))?;
            parsed.push(macro_id);
        }

        Ok(parsed)
    }

    async fn list_links_for_macro_id(
        &self,
        macro_id: &MacroUserIdStr<'_>,
    ) -> Result<Vec<Uuid>, Report> {
        sqlx::query_scalar!(
            "SELECT id FROM email_links WHERE macro_id = $1",
            macro_id.as_ref()
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|err| sanitize_sqlx_error("listing email links", &err))
    }

    async fn verify_link(&self, link_id: Uuid) -> Result<u64, Report> {
        let mismatched = sqlx::query_scalar!(
        r#"
        SELECT count(*) AS "mismatched!"
        FROM email_threads t
        WHERE t.link_id = $1
          AND t.is_signal IS DISTINCT FROM EXISTS (
              SELECT 1
              FROM email_messages m
              WHERE m.thread_id = t.id
                AND NOT EXISTS (
                    SELECT 1 FROM email_message_labels ml
                    JOIN email_labels l ON ml.label_id = l.id
                    WHERE ml.message_id = m.id AND l.name = 'TRASH'
                )
                AND NOT EXISTS (
                    SELECT 1 FROM email_contacts sender_c
                    WHERE sender_c.id = m.from_contact_id
                      AND LOWER(SPLIT_PART(sender_c.email_address, '@', 2)) = $2
                )
                AND (
                    (
                        EXISTS (
                            SELECT 1
                            FROM email_contacts sender_c
                            JOIN email_filters ef
                              ON ef.link_id = m.link_id
                             AND ef.email_address IS NOT NULL
                             AND LOWER(ef.email_address) = LOWER(sender_c.email_address)
                            WHERE sender_c.id = m.from_contact_id
                              AND ef.is_important = TRUE
                        )
                        OR EXISTS (
                            SELECT 1
                            FROM email_contacts sender_c
                            JOIN email_filters ef
                              ON ef.link_id = m.link_id
                             AND ef.email_domain IS NOT NULL
                             AND LOWER(ef.email_domain) = LOWER(SPLIT_PART(sender_c.email_address, '@', 2))
                            WHERE sender_c.id = m.from_contact_id
                              AND ef.is_important = TRUE
                              AND NOT EXISTS (
                                  SELECT 1 FROM email_filters ef_addr
                                  WHERE ef_addr.link_id = m.link_id
                                    AND ef_addr.email_address IS NOT NULL
                                    AND LOWER(ef_addr.email_address) = LOWER(sender_c.email_address)
                                    AND ef_addr.is_important = FALSE
                              )
                        )
                    )
                    OR (
                        NOT (
                            EXISTS (
                                SELECT 1
                                FROM email_contacts sender_c
                                JOIN email_filters ef
                                  ON ef.link_id = m.link_id
                                 AND ef.email_address IS NOT NULL
                                 AND LOWER(ef.email_address) = LOWER(sender_c.email_address)
                                WHERE sender_c.id = m.from_contact_id
                                  AND ef.is_important = FALSE
                            )
                            OR EXISTS (
                                SELECT 1
                                FROM email_contacts sender_c
                                JOIN email_filters ef
                                  ON ef.link_id = m.link_id
                                 AND ef.email_domain IS NOT NULL
                                 AND LOWER(ef.email_domain) = LOWER(SPLIT_PART(sender_c.email_address, '@', 2))
                                WHERE sender_c.id = m.from_contact_id
                                  AND ef.is_important = FALSE
                                  AND NOT EXISTS (
                                      SELECT 1 FROM email_filters ef_addr
                                      WHERE ef_addr.link_id = m.link_id
                                        AND ef_addr.email_address IS NOT NULL
                                        AND LOWER(ef_addr.email_address) = LOWER(sender_c.email_address)
                                        AND ef_addr.is_important = TRUE
                                  )
                            )
                        )
                        AND (
                            m.is_draft = TRUE
                            OR EXISTS (
                                SELECT 1 FROM email_message_labels ml
                                JOIN email_labels l ON ml.label_id = l.id
                                WHERE ml.message_id = m.id
                                  AND l.name IN ('CATEGORY_PERSONAL', 'SENT', 'DRAFT')
                            )
                            OR NOT EXISTS (
                                SELECT 1 FROM email_message_labels ml
                                JOIN email_labels l ON ml.label_id = l.id
                                WHERE ml.message_id = m.id
                                  AND l.name IN ('CATEGORY_UPDATES', 'CATEGORY_PROMOTIONS', 'CATEGORY_SOCIAL', 'CATEGORY_FORUMS')
                            )
                        )
                    )
                )
          )
        "#,
            link_id,
            email_utils::MACRO_NOTIFICATION_SENDER_DOMAIN,
        )
        .fetch_one(&self.pool)
        .await
        .map_err(|err| sanitize_sqlx_error("verifying signal flags", &err))?;

        u64::try_from(mismatched)
            .map_err(|_| report!("verifying signal flags returned a negative count"))
    }

    async fn set_true_only_link(&self, link_id: Uuid) -> Result<u64, Report> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|err| sanitize_sqlx_error("starting signal flag transaction", &err))?;

        let flagged = Self::set_true_in_tx(&mut tx, link_id).await?;

        tx.commit()
            .await
            .map_err(|err| sanitize_sqlx_error("committing signal flag transaction", &err))?;

        Ok(flagged)
    }

    async fn full_recompute_link(&self, link_id: Uuid) -> Result<FullRecomputeResult, Report> {
        let mut tx = self.pool.begin().await.map_err(|err| {
            sanitize_sqlx_error("starting signal flag recompute transaction", &err)
        })?;

        // Full recompute clears first inside the same transaction so readers
        // never observe the intermediate all-false state.
        let cleared_threads = sqlx::query!(
            r#"
                UPDATE email_threads
                SET is_signal = false
                WHERE link_id = $1 AND is_signal
                "#,
            link_id
        )
        .execute(&mut *tx)
        .await
        .map_err(|err| sanitize_sqlx_error("clearing signal flags", &err))?
        .rows_affected();

        let flagged_threads = Self::set_true_in_tx(&mut tx, link_id).await?;

        tx.commit().await.map_err(|err| {
            sanitize_sqlx_error("committing signal flag recompute transaction", &err)
        })?;

        Ok(FullRecomputeResult {
            cleared_threads,
            flagged_threads,
        })
    }
}

/// Tracing subscriber emitting only `backfill_signal_flags` diagnostics to stderr.
pub(crate) fn subscriber(
    operator_filter: EnvFilter,
    diagnostics: impl for<'a> MakeWriter<'a> + Send + Sync + 'static,
) -> impl Subscriber + Send + Sync {
    // Restrict targets independently of RUST_LOG so sqlx and other dependency crates
    // cannot emit credentials, URLs, macro IDs, or email addresses even under RUST_LOG=trace.
    let allowed_targets = filter_fn(|metadata| {
        let target = metadata.target();
        target == "backfill_signal_flags" || target.starts_with("backfill_signal_flags::")
    });

    tracing_subscriber::registry().with(
        tracing_subscriber::fmt::layer()
            .with_writer(diagnostics)
            .with_span_events(FmtSpan::CLOSE)
            .with_filter(operator_filter)
            .with_filter(allowed_targets),
    )
}
