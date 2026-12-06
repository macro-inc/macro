//! `ConnectionRepo` in memory.

use std::collections::BTreeMap;
use std::sync::Mutex;

use async_trait::async_trait;
use connector_core::model::{
    Connection, ConnectionId, MacroUserId, Result, Sealed, Status, StoredConnection,
};
use connector_core::ports::outbound::ConnectionRepo;

/// `ConnectionRepo` in memory, with the production adapter's semantics:
/// owner checks, upsert by (user, provider, account), versioned swaps.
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
        let _ = &self.rows;
        todo!("MemConnectionRepo::rows")
    }
}

#[async_trait]
impl ConnectionRepo for MemConnectionRepo {
    async fn get(&self, _user: &MacroUserId, _id: &ConnectionId) -> Result<StoredConnection> {
        todo!("MemConnectionRepo::get")
    }

    async fn list(&self, _user: &MacroUserId) -> Result<Vec<Connection>> {
        todo!("MemConnectionRepo::list")
    }

    async fn upsert(&self, _row: StoredConnection) -> Result<StoredConnection> {
        todo!("MemConnectionRepo::upsert")
    }

    async fn swap_sealed(
        &self,
        _user: &MacroUserId,
        _id: &ConnectionId,
        _version: u64,
        _sealed: Sealed,
        _expires_at: Option<u64>,
    ) -> Result<bool> {
        todo!("MemConnectionRepo::swap_sealed")
    }

    async fn set_status(
        &self,
        _user: &MacroUserId,
        _id: &ConnectionId,
        _status: Status,
    ) -> Result<()> {
        todo!("MemConnectionRepo::set_status")
    }

    async fn delete(&self, _user: &MacroUserId, _id: &ConnectionId) -> Result<()> {
        todo!("MemConnectionRepo::delete")
    }

    async fn expiring(
        &self,
        _before: u64,
        _limit: usize,
    ) -> Result<Vec<(MacroUserId, ConnectionId)>> {
        todo!("MemConnectionRepo::expiring")
    }
}
