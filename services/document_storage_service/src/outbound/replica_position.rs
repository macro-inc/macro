//! How far the read replica has replayed the primary's writes, read once per
//! sync stream start, so a stream never records a pass as started later
//! than what its reads can see.

use chrono::{DateTime, Utc};
use sqlx::PgPool;

/// The latest commit time a read on `pool` is known to see: the database's
/// `now()` on a primary, or on a replica that has replayed all the WAL it
/// received; otherwise the commit time of the last transaction the replica
/// replayed. `None` when a replica has replayed none since it started.
///
/// A runtime-checked query: it reads no table, so the compile-time check has
/// nothing to verify beyond the one column's type.
#[tracing::instrument(
    name = "soup.sync_stream.replica_position",
    skip_all,
    err(level = "warn")
)]
pub(crate) async fn reads_as_of(pool: &PgPool) -> Result<Option<DateTime<Utc>>, sqlx::Error> {
    sqlx::query_scalar::<_, Option<DateTime<Utc>>>(READS_AS_OF)
        .fetch_one(pool)
        .await
}

const READS_AS_OF: &str = "
    SELECT CASE
        WHEN NOT pg_is_in_recovery()
            OR pg_last_wal_receive_lsn() = pg_last_wal_replay_lsn()
        THEN now()
        ELSE pg_last_xact_replay_timestamp()
    END
";
