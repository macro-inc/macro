//! `RefreshLock` as a Postgres session advisory lock, held on a pooled
//! connection the guard owns until it drops.
#![expect(
    clippy::disallowed_methods,
    reason = "runtime queries: the connector database isn't macrodb, so the workspace's \
              offline query cache can't check them; the contract suite runs each one"
)]

use std::time::Duration;

use async_trait::async_trait;
use connector_core::model::{ConnectionId, Error, Result};
use connector_core::ports::outbound::RefreshLock;
use sqlx::pool::PoolConnection;
use sqlx::{PgPool, Postgres};
use tracing::Instrument;

use super::{db_error, log_db_error};

/// How long `acquire` waits for another holder by default.
const DEFAULT_WAIT: Duration = Duration::from_secs(30);

/// The advisory lock key's text: namespaced, so another use of advisory locks
/// on this database can't collide by accident. Postgres hashes it to the
/// lock's `bigint` key (`hashtextextended`); a hash collision only makes two
/// connections' refreshes take turns.
fn lock_text(id: &ConnectionId) -> String {
    format!("connector.refresh:{}", id.0)
}

const LOCK: &str = "SELECT pg_advisory_lock(hashtextextended($1, 0))";
const UNLOCK: &str = "SELECT pg_advisory_unlock(hashtextextended($1, 0))";

/// One refresh per connection at a time, across instances.
///
/// Each held lock keeps one connection out of `pool`, and each waiter holds
/// one while it waits, so give it a pool of its own, sized for the refreshes
/// that may run at once, rather than the repositories' pool.
#[derive(Clone)]
pub struct PgRefreshLock {
    pool: PgPool,
    wait: Duration,
}

impl PgRefreshLock {
    /// A lock on the connector database that waits up to 30 seconds.
    pub fn new(pool: PgPool) -> Self {
        Self {
            pool,
            wait: DEFAULT_WAIT,
        }
    }

    /// The same lock, waiting up to `wait` for another holder before
    /// `acquire` gives up with `Unavailable`.
    pub fn with_wait(self, wait: Duration) -> Self {
        Self { wait, ..self }
    }
}

/// A connection with a lock request in flight. If the request is abandoned
/// (a timeout, a cancelled caller) Postgres may still grant the lock, so the
/// connection is closed rather than handed back to the pool holding it.
struct Waiting(Option<PoolConnection<Postgres>>);

impl Drop for Waiting {
    fn drop(&mut self) {
        if let Some(conn) = self.0.as_mut() {
            conn.close_on_drop();
        }
    }
}

/// The held lock. Dropping it unlocks on a spawned task and returns the
/// connection to the pool; if unlocking fails, or there is no runtime to
/// run it on, the connection is closed instead, which releases every
/// advisory lock its session holds.
struct Held {
    conn: Option<PoolConnection<Postgres>>,
    key: String,
    connection_id: String,
}

impl Drop for Held {
    fn drop(&mut self) {
        let Some(mut conn) = self.conn.take() else {
            return;
        };
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            // Dropping a detached connection closes its socket synchronously.
            drop(conn.detach());
            return;
        };
        let key = std::mem::take(&mut self.key);
        let span = tracing::debug_span!(
            "connector.refresh_lock.release",
            connection_id = %self.connection_id,
            unlocked = tracing::field::Empty,
        );
        runtime.spawn(
            async move {
                let unlocked = sqlx::query_scalar::<_, bool>(UNLOCK)
                    .bind(&key)
                    .fetch_one(&mut *conn)
                    .await
                    .inspect_err(|e| log_db_error("refresh_lock.release", e))
                    .unwrap_or(false);
                tracing::Span::current().record("unlocked", unlocked);
                if !unlocked {
                    conn.close_on_drop();
                }
            }
            .instrument(span),
        );
    }
}

#[async_trait]
impl RefreshLock for PgRefreshLock {
    #[tracing::instrument(name = "connector.refresh_lock.acquire", skip_all, fields(connection_id = %id.0), err)]
    async fn acquire(&self, id: &ConnectionId) -> Result<Box<dyn Send>> {
        const OP: &str = "refresh_lock.acquire";
        let key = lock_text(id);
        let conn = self.pool.acquire().await.map_err(|e| db_error(OP, e))?;
        let mut waiting = Waiting(Some(conn));
        let Some(conn) = waiting.0.as_mut() else {
            return Err(Error::Unavailable);
        };
        let locked =
            tokio::time::timeout(self.wait, sqlx::query(LOCK).bind(&key).execute(&mut **conn))
                .await;
        match locked {
            Ok(Ok(_)) => Ok(Box::new(Held {
                conn: waiting.0.take(),
                key,
                connection_id: id.0.clone(),
            })),
            Ok(Err(e)) => Err(db_error(OP, e)),
            Err(_) => {
                tracing::warn!(
                    wait_secs = self.wait.as_secs(),
                    "timed out waiting for another refresh"
                );
                Err(Error::Unavailable)
            }
        }
    }
}
