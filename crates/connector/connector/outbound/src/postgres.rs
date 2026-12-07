//! Postgres adapters for the storage ports, on the connector service's own
//! database (not macrodb): [`PgConnectionRepo`], [`PgSessionRepo`],
//! [`PgClientRegistry`], [`PgRefreshLock`] and [`PgAudit`]. The schema is in
//! `migrations/`; the binary applies it with [`MIGRATOR`] at startup.
//!
//! Queries are runtime `sqlx::query*` with typed row structs, not the checked
//! macros: the workspace's offline query cache is prepared against macrodb, which
//! doesn't have these tables (see the crate's `AGENTS.md`). The contract suites
//! run every query against a real Postgres instead.
#![deny(missing_docs)]

mod audit;
mod clients;
mod connections;
mod lock;
mod sessions;

pub use audit::PgAudit;
pub use clients::PgClientRegistry;
pub use connections::PgConnectionRepo;
pub use lock::PgRefreshLock;
pub use sessions::PgSessionRepo;

use connector_core::model::{Error, Result, SessionId};
use sqlx::migrate::Migrator;

/// The connector database's migrations (`migrations/` in this crate). The
/// binary runs `MIGRATOR.run(&pool)` before serving.
pub static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

/// What spans record for a session: the first 8 hex digits of its ID's
/// SHA-256. A pending session's ID is a bearer capability (it finishes the
/// hosted flow), so the ID itself never goes in a span.
pub(crate) fn session_tag(id: &SessionId) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(id.0.as_bytes());
    hex::encode(&digest[..4])
}

/// A database failure as the ports report it: a unique violation is
/// `Invalid` (a refused duplicate), anything else `Unavailable`. Logged by
/// [`log_db_error`].
pub(crate) fn db_error(op: &'static str, e: sqlx::Error) -> Error {
    log_db_error(op, &e);
    match &e {
        sqlx::Error::Database(db) if db.is_unique_violation() => {
            Error::Invalid(format!("{op}: that row already exists"))
        }
        _ => Error::Unavailable,
    }
}

/// Logs a database failure by kind only: a Postgres error's detail can quote
/// a row (and a row holds a `MacroUserId`, which is an email), so only its
/// code and constraint are logged.
pub(crate) fn log_db_error(op: &'static str, e: &sqlx::Error) {
    match e {
        sqlx::Error::Database(db) => {
            let code = db.code().unwrap_or_default().into_owned();
            let constraint = db.constraint().unwrap_or_default();
            if db.is_unique_violation() {
                tracing::warn!(op, code, constraint, "refused by a unique constraint");
            } else {
                tracing::error!(op, code, constraint, kind = "database", "database error");
            }
        }
        other => tracing::error!(op, kind = error_kind(other), "database error"),
    }
}

/// A fixed name for a non-database sqlx error (their text can quote values).
fn error_kind(e: &sqlx::Error) -> &'static str {
    match e {
        sqlx::Error::PoolTimedOut => "pool_timed_out",
        sqlx::Error::PoolClosed => "pool_closed",
        sqlx::Error::Io(_) => "io",
        sqlx::Error::Tls(_) => "tls",
        sqlx::Error::Protocol(_) => "protocol",
        sqlx::Error::RowNotFound => "row_not_found",
        sqlx::Error::ColumnDecode { .. } | sqlx::Error::Decode(_) => "decode",
        sqlx::Error::ColumnNotFound(_) | sqlx::Error::ColumnIndexOutOfBounds { .. } => "column",
        sqlx::Error::Encode(_) => "encode",
        sqlx::Error::Migrate(_) => "migrate",
        sqlx::Error::WorkerCrashed => "worker_crashed",
        _ => "other",
    }
}

/// A port's `u64` seconds as a column value; past `i64::MAX` is refused.
pub(crate) fn to_db_secs(v: u64) -> Result<i64> {
    i64::try_from(v).map_err(|_| Error::Invalid("time out of range".into()))
}

/// A bound in a `<` comparison: anything past `i64::MAX` is "after every row".
pub(crate) fn bound_secs(v: u64) -> i64 {
    i64::try_from(v).unwrap_or(i64::MAX)
}

/// A column's seconds back as `u64`; a negative value is a corrupt row.
pub(crate) fn from_db_secs(op: &'static str, v: i64) -> Result<u64> {
    u64::try_from(v).map_err(|_| corrupt(op, "negative time"))
}

/// A `LIMIT` from a port's `usize`.
pub(crate) fn db_limit(limit: usize) -> i64 {
    i64::try_from(limit).unwrap_or(i64::MAX)
}

/// A stored row that doesn't decode into the model: logged by kind, reported
/// as `Unavailable`.
pub(crate) fn corrupt(op: &'static str, what: &'static str) -> Error {
    tracing::error!(op, what, kind = "corrupt_row", "stored row doesn't decode");
    Error::Unavailable
}

/// A stored `MacroUserId`.
pub(crate) fn user_from_db(
    op: &'static str,
    v: String,
) -> Result<connector_core::model::MacroUserId> {
    connector_core::model::MacroUserId::try_from(v).map_err(|_| corrupt(op, "user_id"))
}

#[cfg(test)]
pub(crate) mod test;
