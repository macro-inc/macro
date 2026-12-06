//! `SessionRepo` in memory.

use std::collections::BTreeMap;
use std::sync::Mutex;

use async_trait::async_trait;
use connector_core::model::{
    FlowState, MacroUserId, Result, SessionId, SessionOutcome, StoredSession,
};
use connector_core::ports::outbound::SessionRepo;

/// `SessionRepo` in memory: single-use sessions, first finish wins.
#[derive(Default)]
pub struct MemSessionRepo {
    sessions: Mutex<BTreeMap<SessionId, StoredSession>>,
}

impl MemSessionRepo {
    /// An empty repo.
    pub fn new() -> Self {
        Self::default()
    }

    /// Every stored session, for assertions.
    pub fn sessions(&self) -> Vec<StoredSession> {
        let _ = &self.sessions;
        todo!("MemSessionRepo::sessions")
    }
}

#[async_trait]
impl SessionRepo for MemSessionRepo {
    async fn create(&self, _session: StoredSession) -> Result<()> {
        todo!("MemSessionRepo::create")
    }

    async fn pending(&self, _id: &SessionId) -> Result<StoredSession> {
        todo!("MemSessionRepo::pending")
    }

    async fn set_state(&self, _id: &SessionId, _state: FlowState) -> Result<()> {
        todo!("MemSessionRepo::set_state")
    }

    async fn finish(&self, _id: &SessionId, _outcome: SessionOutcome) -> Result<()> {
        todo!("MemSessionRepo::finish")
    }

    async fn outcome(&self, _user: &MacroUserId, _id: &SessionId) -> Result<SessionOutcome> {
        todo!("MemSessionRepo::outcome")
    }

    async fn overdue(&self, _now: u64, _limit: usize) -> Result<Vec<SessionId>> {
        todo!("MemSessionRepo::overdue")
    }
}
