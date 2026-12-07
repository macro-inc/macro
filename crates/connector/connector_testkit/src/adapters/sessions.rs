//! `SessionRepo` in memory.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use connector_core::model::{
    Error, FlowState, MacroUserId, Result, SessionId, SessionOutcome, StoredSession,
};
use connector_core::ports::outbound::SessionRepo;

/// `SessionRepo` in memory: single-use sessions, first finish wins.
///
/// - `create` with an ID already stored is `Invalid` and changes nothing.
/// - `pending` and `set_state` see only sessions still `Pending` (whatever
///   their `expires_at`: time is the core's business); anything else is `NotFound`.
/// - `finish` on a missing session is `NotFound`; on a finished one, or with
///   `SessionOutcome::Pending` as the outcome, `Invalid`.
/// - `overdue(now, _)` lists pending sessions with `expires_at < now`: a
///   session is overdue from the second after it expires, never at its
///   expiry second. Oldest expiry first, then by `SessionId`.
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
        self.lock().values().cloned().collect()
    }

    fn lock(&self) -> MutexGuard<'_, BTreeMap<SessionId, StoredSession>> {
        self.sessions.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn is_pending(session: &StoredSession) -> bool {
    matches!(session.outcome, SessionOutcome::Pending)
}

#[async_trait]
impl SessionRepo for MemSessionRepo {
    async fn create(&self, session: StoredSession) -> Result<()> {
        let mut sessions = self.lock();
        if sessions.contains_key(&session.id) {
            return Err(Error::Invalid(format!(
                "session id {} already exists",
                session.id.0
            )));
        }
        sessions.insert(session.id.clone(), session);
        Ok(())
    }

    async fn pending(&self, id: &SessionId) -> Result<StoredSession> {
        self.lock()
            .get(id)
            .filter(|s| is_pending(s))
            .cloned()
            .ok_or(Error::NotFound)
    }

    async fn set_state(&self, id: &SessionId, state: FlowState) -> Result<()> {
        let mut sessions = self.lock();
        let session = sessions
            .get_mut(id)
            .filter(|s| is_pending(s))
            .ok_or(Error::NotFound)?;
        session.state = state;
        Ok(())
    }

    async fn swap_state(
        &self,
        id: &SessionId,
        expected: &FlowState,
        new: FlowState,
    ) -> Result<bool> {
        let mut sessions = self.lock();
        let session = sessions
            .get_mut(id)
            .filter(|s| is_pending(s))
            .ok_or(Error::NotFound)?;
        if &session.state != expected {
            return Ok(false);
        }
        session.state = new;
        Ok(true)
    }

    async fn finish(&self, id: &SessionId, outcome: SessionOutcome) -> Result<()> {
        if matches!(outcome, SessionOutcome::Pending) {
            return Err(Error::Invalid("a session can't finish as Pending".into()));
        }
        let mut sessions = self.lock();
        let session = sessions.get_mut(id).ok_or(Error::NotFound)?;
        if !is_pending(session) {
            return Err(Error::Invalid(format!(
                "session {} has already finished",
                id.0
            )));
        }
        session.outcome = outcome;
        Ok(())
    }

    async fn outcome(&self, user: &MacroUserId, id: &SessionId) -> Result<SessionOutcome> {
        self.lock()
            .get(id)
            .filter(|s| &s.user == user)
            .map(|s| s.outcome.clone())
            .ok_or(Error::NotFound)
    }

    async fn overdue(&self, now: u64, limit: usize) -> Result<Vec<SessionId>> {
        let sessions = self.lock();
        let mut due: Vec<&StoredSession> = sessions
            .values()
            .filter(|s| is_pending(s) && s.expires_at < now)
            .collect();
        due.sort_by(|a, b| {
            a.expires_at
                .cmp(&b.expires_at)
                .then_with(|| a.id.cmp(&b.id))
        });
        Ok(due.into_iter().take(limit).map(|s| s.id.clone()).collect())
    }
}

#[cfg(test)]
mod test;
