//! What an operator checks before and between the rollout's steps.

use sqlx::{PgExecutor, PgPool};

/// The projection's state on one server, from catalog and control reads only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    /// Whether the server is a standby (a read replica).
    pub in_recovery: bool,
    /// The server's `server_version`.
    pub server_version: String,
    /// The session's `statement_timeout`; the audit runs as one statement.
    pub statement_timeout: String,
    /// When maintenance last came on; `None` while the triggers are off.
    pub maintained_since: Option<String>,
    /// When a backfill that began under the current maintenance finished.
    pub backfilled_at: Option<String>,
    /// How many of the 20 maintenance triggers are enabled.
    pub enabled_triggers: i64,
    /// Whether reads may trust the table (`source_items_exact()`).
    pub exact: bool,
    /// Read indexes that are missing or invalid.
    pub unusable_indexes: Vec<String>,
    /// Logical replication slots, each a subscriber the triggers would also fire on.
    pub logical_slots: Vec<String>,
    /// How far the server's WAL goes: inserted on a primary, replayed on a standby. `None` on a
    /// standby before any replay.
    pub wal_lsn: Option<String>,
    /// On a standby, how long ago the last transaction it replayed committed on the primary.
    /// It also grows while the primary commits nothing, so it is an upper bound on the lag,
    /// not the lag. `None` on a primary or before any replay.
    pub last_replayed_commit_age: Option<String>,
    /// `hot_standby_feedback`: when off, a long audit on a replica can be cancelled.
    pub hot_standby_feedback: String,
    /// `max_standby_streaming_delay`: how long replay waits for a conflicting query.
    pub max_standby_streaming_delay: String,
    /// Estimated documents, chats and projects: what a backfill rewrites.
    pub items_estimate: i64,
    /// Estimated `source_items` rows.
    pub rows_estimate: i64,
    /// `source_items` with its indexes and TOAST, human readable.
    pub table_size: String,
}

/// Reads the projection's state. Cheap on the primary and on a replica.
pub async fn read(pool: &PgPool) -> Result<Status, sqlx::Error> {
    let row = sqlx::query_file!("src/status.sql").fetch_one(pool).await?;
    Ok(Status {
        in_recovery: row.in_recovery,
        server_version: row.server_version,
        statement_timeout: row.statement_timeout,
        maintained_since: row.maintained_since,
        backfilled_at: row.backfilled_at,
        enabled_triggers: row.enabled_triggers,
        exact: row.exact,
        unusable_indexes: row.unusable_indexes,
        logical_slots: row.logical_slots,
        wal_lsn: row.wal_lsn,
        last_replayed_commit_age: row.last_replayed_commit_age,
        hot_standby_feedback: row.hot_standby_feedback,
        max_standby_streaming_delay: row.max_standby_streaming_delay,
        items_estimate: row.items_estimate,
        rows_estimate: row.rows_estimate,
        table_size: row.table_size,
    })
}

/// Whether the server is a standby, for checking a URL points where the operator meant.
pub async fn in_recovery(executor: impl PgExecutor<'_>) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar!(r#"SELECT pg_catalog.pg_is_in_recovery() AS "in_recovery!""#)
        .fetch_one(executor)
        .await
}

/// How far the server's WAL goes: the position inserted on a primary (past every commit that
/// returned, however `synchronous_commit` is set), the position replayed on a standby. A standby whose replayed position is at or past the one a primary printed when the
/// backfill ended has the whole backfill.
pub async fn wal_position(pool: &PgPool) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT (CASE WHEN pg_catalog.pg_is_in_recovery() THEN pg_catalog.pg_last_wal_replay_lsn()
                       ELSE pg_catalog.pg_current_wal_insert_lsn() END)::text AS wal_lsn"#
    )
    .fetch_one(pool)
    .await
}
