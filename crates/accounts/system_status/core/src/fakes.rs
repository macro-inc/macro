//! In-memory port implementations for tests.

use std::sync::Mutex;

use crate::{
    models::{CurrentSystemStatus, StatusUpdate},
    ports::{StatusBroadcaster, SystemStatusRepo},
};

/// The error the fakes return when told to fail.
#[derive(Debug, thiserror::Error)]
#[error("fake failure")]
pub struct FakeError;

/// A repository that keeps status updates in memory.
#[derive(Default)]
pub struct FakeRepo {
    /// The stored updates, oldest first.
    pub updates: Mutex<Vec<StatusUpdate>>,
}

impl SystemStatusRepo for FakeRepo {
    type Err = FakeError;

    async fn insert_update(&self, update: &StatusUpdate) -> Result<(), FakeError> {
        self.updates.lock().unwrap().push(update.clone());
        Ok(())
    }

    async fn latest_update(&self) -> Result<Option<StatusUpdate>, FakeError> {
        Ok(self.updates.lock().unwrap().last().cloned())
    }

    async fn list_updates(&self, limit: u16) -> Result<Vec<StatusUpdate>, FakeError> {
        Ok(self
            .updates
            .lock()
            .unwrap()
            .iter()
            .rev()
            .take(usize::from(limit))
            .cloned()
            .collect())
    }
}

/// A broadcaster that records what it sends.
#[derive(Default)]
pub struct FakeBroadcaster {
    /// Fail every broadcast.
    pub fail: bool,
    /// The statuses broadcast so far.
    pub sent: Mutex<Vec<CurrentSystemStatus>>,
}

impl StatusBroadcaster for FakeBroadcaster {
    type Err = FakeError;

    async fn broadcast(&self, status: &CurrentSystemStatus) -> Result<(), FakeError> {
        if self.fail {
            return Err(FakeError);
        }
        self.sent.lock().unwrap().push(status.clone());
        Ok(())
    }
}
