//! `RefreshLock` in memory.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;
use connector_core::model::{ConnectionId, Result};
use connector_core::ports::outbound::RefreshLock;

/// `RefreshLock` in memory: one holder per connection; others wait. Each
/// connection has its own `tokio::sync::Mutex`, and the guard is its owned
/// guard, so dropping it (on any task) lets the next waiter in.
#[derive(Default)]
pub struct MemRefreshLock {
    locks: Mutex<HashMap<ConnectionId, Arc<tokio::sync::Mutex<()>>>>,
    acquisitions: AtomicUsize,
}

impl MemRefreshLock {
    /// No locks held.
    pub fn new() -> Self {
        Self::default()
    }

    /// How many times any lock was acquired, for assertions.
    pub fn acquisitions(&self) -> usize {
        self.acquisitions.load(Ordering::SeqCst)
    }

    fn lock_for(&self, id: &ConnectionId) -> Arc<tokio::sync::Mutex<()>> {
        self.locks
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(id.clone())
            .or_default()
            .clone()
    }
}

#[async_trait]
impl RefreshLock for MemRefreshLock {
    async fn acquire(&self, id: &ConnectionId) -> Result<Box<dyn Send>> {
        let guard = self.lock_for(id).lock_owned().await;
        self.acquisitions.fetch_add(1, Ordering::SeqCst);
        Ok(Box::new(guard))
    }
}

#[cfg(test)]
mod test;
