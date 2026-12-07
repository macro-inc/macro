//! `ConnectionRepo` in memory.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use connector_core::model::{
    Connection, ConnectionId, Error, MacroUserId, Result, Sealed, Status, StoredConnection,
};
use connector_core::ports::outbound::ConnectionRepo;

/// The version a newly inserted row gets, whatever the caller's row says.
/// Each credential change (a reconnect through `upsert`, a `swap_sealed`)
/// adds one; `set_status` doesn't change it.
pub const INITIAL_VERSION: u64 = 1;

/// `ConnectionRepo` in memory, with the production adapter's semantics:
/// owner checks, upsert by (user, provider, account), versioned swaps.
///
/// - Another user's row is `NotFound` to every method, exactly like a missing one.
/// - `upsert` matches on (user, provider, account ID). A match keeps its
///   `ConnectionId` and takes everything else from the new row, with the
///   version bumped; otherwise the row is inserted as given at
///   [`INITIAL_VERSION`]. A new row whose ID is already some other row's is
///   `Invalid` (a primary key clash in production) and changes nothing.
/// - `swap_sealed` on a missing or foreign row is `NotFound`; at a stale
///   version it is `Ok(false)`.
/// - `expiring` orders by expiry, then by `ConnectionId`.
#[derive(Default)]
pub struct MemConnectionRepo {
    rows: Mutex<BTreeMap<ConnectionId, StoredConnection>>,
}

impl MemConnectionRepo {
    /// An empty repo.
    pub fn new() -> Self {
        Self::default()
    }

    /// Every stored row, for assertions.
    pub fn rows(&self) -> Vec<StoredConnection> {
        self.lock().values().cloned().collect()
    }

    fn lock(&self) -> MutexGuard<'_, BTreeMap<ConnectionId, StoredConnection>> {
        self.rows.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The caller's row, if it exists and belongs to `user`.
fn owned<'a>(
    rows: &'a mut BTreeMap<ConnectionId, StoredConnection>,
    user: &MacroUserId,
    id: &ConnectionId,
) -> Result<&'a mut StoredConnection> {
    rows.get_mut(id)
        .filter(|row| &row.connection.user == user)
        .ok_or(Error::NotFound)
}

/// Whether two rows are the same account: (user, provider, account ID).
fn same_account(a: &Connection, b: &Connection) -> bool {
    a.user == b.user && a.provider == b.provider && a.account.id == b.account.id
}

#[async_trait]
impl ConnectionRepo for MemConnectionRepo {
    async fn get(&self, user: &MacroUserId, id: &ConnectionId) -> Result<StoredConnection> {
        owned(&mut self.lock(), user, id).map(|row| row.clone())
    }

    async fn list(&self, user: &MacroUserId) -> Result<Vec<Connection>> {
        Ok(self
            .lock()
            .values()
            .filter(|row| &row.connection.user == user)
            .map(|row| row.connection.clone())
            .collect())
    }

    async fn upsert(&self, mut row: StoredConnection) -> Result<StoredConnection> {
        let mut rows = self.lock();
        let existing = rows
            .values()
            .find(|r| same_account(&r.connection, &row.connection))
            .map(|r| (r.connection.id.clone(), r.version));
        match existing {
            Some((id, version)) => {
                row.connection.id = id.clone();
                row.version = version + 1;
                rows.insert(id, row.clone());
            }
            None => {
                if rows.contains_key(&row.connection.id) {
                    return Err(Error::Invalid(format!(
                        "connection id {} is already in use",
                        row.connection.id.0
                    )));
                }
                row.version = INITIAL_VERSION;
                rows.insert(row.connection.id.clone(), row.clone());
            }
        }
        Ok(row)
    }

    async fn swap_sealed(
        &self,
        user: &MacroUserId,
        id: &ConnectionId,
        version: u64,
        sealed: Sealed,
        expires_at: Option<u64>,
        issued_at: Option<u64>,
    ) -> Result<bool> {
        let mut rows = self.lock();
        let row = owned(&mut rows, user, id)?;
        if row.version != version {
            return Ok(false);
        }
        row.sealed = sealed;
        row.expires_at = expires_at;
        row.issued_at = issued_at;
        row.version += 1;
        Ok(true)
    }

    async fn set_status(
        &self,
        user: &MacroUserId,
        id: &ConnectionId,
        status: Status,
    ) -> Result<()> {
        owned(&mut self.lock(), user, id)?.connection.status = status;
        Ok(())
    }

    async fn delete(&self, user: &MacroUserId, id: &ConnectionId) -> Result<()> {
        let mut rows = self.lock();
        owned(&mut rows, user, id)?;
        rows.remove(id);
        Ok(())
    }

    async fn expiring(
        &self,
        before: u64,
        limit: usize,
    ) -> Result<Vec<(MacroUserId, ConnectionId)>> {
        let rows = self.lock();
        let mut due: Vec<(u64, &StoredConnection)> = rows
            .values()
            .filter(|row| row.connection.status == Status::Active)
            .filter_map(|row| row.expires_at.filter(|at| *at < before).map(|at| (at, row)))
            .collect();
        due.sort_by(|(a_at, a), (b_at, b)| {
            a_at.cmp(b_at)
                .then_with(|| a.connection.id.cmp(&b.connection.id))
        });
        Ok(due
            .into_iter()
            .take(limit)
            .map(|(_, row)| (row.connection.user.clone(), row.connection.id.clone()))
            .collect())
    }
}

#[cfg(test)]
mod test;
