//! `RefreshLock` as a Postgres session advisory lock, held on a pooled
//! connection the guard owns until it drops, behind a per-connection lock in
//! this process so same-instance waiters wait in memory, not on the pool.
#![expect(
    clippy::disallowed_methods,
    reason = "runtime queries: the connector database isn't macrodb, so the workspace's \
              offline query cache can't check them; the contract suite runs each one"
)]

use std::collections::HashMap;
use std::sync::{Arc, Mutex as StdMutex, PoisonError, Weak};
use std::time::Duration;

use async_trait::async_trait;
use connector_core::model::{ConnectionId, Error, Result};
use connector_core::ports::outbound::RefreshLock;
use sqlx::pool::PoolConnection;
use sqlx::{PgPool, Postgres};
use tokio::sync::{Mutex as AsyncMutex, OwnedMutexGuard};
use tokio::time::Instant;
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

/// This process's per-connection locks, by connection ID. An entry lives
/// while some `acquire` holds or waits for it; the last one out removes it.
pub(super) type LocalLocks = StdMutex<HashMap<String, Weak<AsyncMutex<()>>>>;

/// One refresh per connection at a time, across instances.
///
/// `acquire` first takes this process's lock for the connection, then a
/// pooled connection and the advisory lock, so each instance uses at most
/// one pool connection per connection ID, held or awaited. Give it a pool of
/// its own, sized for the distinct connections that may refresh at once,
/// with an acquire timeout no shorter than the lock's wait. Clones share the
/// process's locks; separate [`PgRefreshLock::new`]s don't (each stands for
/// an instance).
#[derive(Clone)]
pub struct PgRefreshLock {
    pool: PgPool,
    wait: Duration,
    pub(super) local: Arc<LocalLocks>,
}

impl PgRefreshLock {
    /// A lock on the connector database that waits up to 30 seconds.
    pub fn new(pool: PgPool) -> Self {
        Self {
            pool,
            wait: DEFAULT_WAIT,
            local: Arc::default(),
        }
    }

    /// The same lock, waiting up to `wait` in all (for this process's lock,
    /// a pool connection and the advisory lock) before `acquire` gives up
    /// with `Unavailable`.
    pub fn with_wait(self, wait: Duration) -> Self {
        Self { wait, ..self }
    }

    /// This process's lock for `key`, shared with every other `acquire` on
    /// it now.
    fn local_slot(&self, key: &str) -> LocalSlot {
        let mut locks = self.local.lock().unwrap_or_else(PoisonError::into_inner);
        let mutex = match locks.get(key).and_then(Weak::upgrade) {
            Some(mutex) => mutex,
            None => {
                let mutex = Arc::new(AsyncMutex::new(()));
                locks.insert(key.to_owned(), Arc::downgrade(&mutex));
                mutex
            }
        };
        LocalSlot {
            locks: self.local.clone(),
            key: key.to_owned(),
            mutex: Some(mutex),
            guard: None,
        }
    }
}

/// A share in this process's lock for one connection, held (`guard`) or
/// awaited. Dropping the last share removes the map's entry.
struct LocalSlot {
    locks: Arc<LocalLocks>,
    key: String,
    mutex: Option<Arc<AsyncMutex<()>>>,
    guard: Option<OwnedMutexGuard<()>>,
}

impl LocalSlot {
    async fn lock(&mut self) {
        if let Some(mutex) = &self.mutex {
            self.guard = Some(mutex.clone().lock_owned().await);
        }
    }
}

impl Drop for LocalSlot {
    fn drop(&mut self) {
        drop(self.guard.take());
        // Shares are only taken under the map's lock, so a dead entry seen
        // under it stays dead.
        let mut locks = self.locks.lock().unwrap_or_else(PoisonError::into_inner);
        drop(self.mutex.take());
        if locks
            .get(&self.key)
            .is_some_and(|entry| entry.strong_count() == 0)
        {
            locks.remove(&self.key);
        }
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
/// connection to the pool, then lets this process's next waiter in; if
/// unlocking fails, or there is no runtime to run it on, the connection is
/// closed instead, which releases every advisory lock its session holds.
struct Held {
    conn: Option<PoolConnection<Postgres>>,
    local: Option<LocalSlot>,
    key: String,
    connection_id: String,
}

impl Drop for Held {
    fn drop(&mut self) {
        let local = self.local.take();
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
                drop(conn);
                // Only now: the next local waiter's advisory lock is free.
                drop(local);
            }
            .instrument(span),
        );
    }
}

/// `acquire` gave up waiting: logged with the phase it was in.
fn gave_up(wait: Duration, phase: &'static str) -> Error {
    tracing::warn!(
        wait_secs = wait.as_secs(),
        phase,
        "timed out waiting for another refresh"
    );
    Error::Unavailable
}

#[async_trait]
impl RefreshLock for PgRefreshLock {
    #[tracing::instrument(name = "connector.refresh_lock.acquire", skip_all, fields(connection_id = %id.0), err)]
    async fn acquire(&self, id: &ConnectionId) -> Result<Box<dyn Send>> {
        const OP: &str = "refresh_lock.acquire";
        let deadline = Instant::now() + self.wait;
        let key = lock_text(id);

        let mut local = self.local_slot(&key);
        tokio::time::timeout_at(deadline, local.lock())
            .instrument(tracing::debug_span!("connector.refresh_lock.local"))
            .await
            .map_err(|_| gave_up(self.wait, "local"))?;

        let conn = tokio::time::timeout_at(deadline, self.pool.acquire())
            .await
            .map_err(|_| gave_up(self.wait, "pool"))?
            .map_err(|e| db_error(OP, e))?;
        let mut waiting = Waiting(Some(conn));
        let Some(conn) = waiting.0.as_mut() else {
            return Err(Error::Unavailable);
        };
        let locked =
            tokio::time::timeout_at(deadline, sqlx::query(LOCK).bind(&key).execute(&mut **conn))
                .await;
        match locked {
            Ok(Ok(_)) => Ok(Box::new(Held {
                conn: waiting.0.take(),
                local: Some(local),
                key,
                connection_id: id.0.clone(),
            })),
            Ok(Err(e)) => Err(db_error(OP, e)),
            Err(_) => Err(gave_up(self.wait, "advisory")),
        }
    }
}
