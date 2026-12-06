//! `RefreshLock` in memory.

use async_trait::async_trait;
use connector_core::model::{ConnectionId, Result};
use connector_core::ports::outbound::RefreshLock;

/// `RefreshLock` in memory: one holder per connection; others wait.
#[derive(Default)]
pub struct MemRefreshLock {}

impl MemRefreshLock {
    /// No locks held.
    pub fn new() -> Self {
        Self::default()
    }

    /// How many times any lock was acquired, for assertions.
    pub fn acquisitions(&self) -> usize {
        todo!("MemRefreshLock::acquisitions")
    }
}

#[async_trait]
impl RefreshLock for MemRefreshLock {
    async fn acquire(&self, _id: &ConnectionId) -> Result<Box<dyn Send>> {
        todo!("MemRefreshLock::acquire")
    }
}
