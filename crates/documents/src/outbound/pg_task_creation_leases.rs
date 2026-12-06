//! PostgreSQL advisory locks that admit one task creation attempt per id.

use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::domain::ports::create::TaskCreationLeases;

#[cfg(test)]
mod test;

/// The most task creations one process runs at once; each holds a connection.
const MAX_LEASES: u32 = 8;

/// One transaction-scoped advisory lock per task id being created.
#[derive(Clone)]
pub struct PgTaskCreationLeases {
    leases: PgPool,
}

impl PgTaskCreationLeases {
    /// Leases on the database `pool` connects to. A lease holds a connection
    /// for the whole create, so they come from their own small pool and can't
    /// starve the queries the create itself runs.
    pub fn new(pool: &PgPool) -> Self {
        let leases = sqlx::postgres::PgPoolOptions::new()
            .max_connections(pool.options().get_max_connections().min(MAX_LEASES))
            .acquire_timeout(std::time::Duration::from_secs(5))
            .idle_timeout(std::time::Duration::from_secs(60))
            .connect_lazy_with(pool.connect_options().as_ref().clone());
        Self { leases }
    }
}

impl TaskCreationLeases for PgTaskCreationLeases {
    type Err = sqlx::Error;
    type Lease = Transaction<'static, Postgres>;

    #[tracing::instrument(skip_all, fields(document_id = %id), err)]
    async fn try_acquire(&self, id: Uuid) -> Result<Option<Self::Lease>, Self::Err> {
        // The transaction only holds the lock; the create writes through its
        // own connections. It ends, and the lock with it, when the lease drops
        // or the process stops.
        let mut lease = self.leases.begin().await?;
        // The lease idles while the create runs; an idle transaction timeout
        // must not release it.
        sqlx::query!("SET LOCAL idle_in_transaction_session_timeout = 0")
            .execute(lease.as_mut())
            .await?;
        let locked = sqlx::query_scalar!(
            "SELECT pg_try_advisory_xact_lock(hashtextextended($1,0)) AS locked",
            format!("task-create:{id}")
        )
        .fetch_one(lease.as_mut())
        .await?;
        Ok((locked == Some(true)).then_some(lease))
    }
}
