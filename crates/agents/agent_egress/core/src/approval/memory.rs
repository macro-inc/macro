//! Approvals and their signals in one process: tests and single-process
//! tooling, and the fan-out the Postgres listener shares.

use std::sync::Arc;

use agent_runtime_protocol::domain::tool_approval::ToolApprovalStatus;
use macro_user_id::user_id::MacroUserIdStr;
use macro_uuid::Uuid;
use tokio::sync::broadcast;

use crate::approval::{StandingApproval, ToolApproval, ToolApprovalId};
use crate::error::EgressError;
use crate::model::AgentSessionId;
use crate::ports::{ToolApprovalSignals, ToolApprovalStore, ToolApprovalSubscription};

/// A waiter on one approval id among every resolution the process hears.
pub struct BroadcastSubscription {
    id: Uuid,
    receiver: broadcast::Receiver<Uuid>,
}

impl BroadcastSubscription {
    /// Wait on `id` among the resolutions `receiver` hears.
    #[must_use]
    pub fn new(id: ToolApprovalId, receiver: broadcast::Receiver<Uuid>) -> Self {
        Self {
            id: id.as_uuid(),
            receiver,
        }
    }
}

impl ToolApprovalSubscription for BroadcastSubscription {
    async fn changed(&mut self) {
        loop {
            match self.receiver.recv().await {
                Ok(id) if id == self.id => return,
                Ok(_) => {}
                // Missed some: this one may be among them.
                Err(broadcast::error::RecvError::Lagged(_)) => return,
                // The listener is gone; the hold's keepalive re-reads.
                Err(broadcast::error::RecvError::Closed) => {
                    std::future::pending::<()>().await;
                }
            }
        }
    }
}

/// Signals within one process, for tests and single-process tooling.
#[derive(Clone, Default)]
pub struct InProcessToolApprovalSignals {
    resolved: Arc<std::sync::OnceLock<broadcast::Sender<Uuid>>>,
}

impl InProcessToolApprovalSignals {
    fn sender(&self) -> &broadcast::Sender<Uuid> {
        self.resolved.get_or_init(|| broadcast::channel(256).0)
    }

    /// Wake whoever waits on `id`.
    pub fn notify(&self, id: ToolApprovalId) {
        let _ = self.sender().send(id.as_uuid());
    }
}

impl ToolApprovalSignals for InProcessToolApprovalSignals {
    type Subscription = BroadcastSubscription;

    fn subscribe(&self, id: ToolApprovalId) -> BroadcastSubscription {
        BroadcastSubscription {
            id: id.as_uuid(),
            receiver: self.sender().subscribe(),
        }
    }
}

/// [`ToolApprovalStore`] in memory, waking its own signals: tests and
/// single-process tooling. Clones share one store.
#[derive(Clone, Default)]
pub struct InMemoryToolApprovalStore {
    rows: Arc<std::sync::Mutex<std::collections::HashMap<ToolApprovalId, ToolApproval>>>,
    standing: Arc<std::sync::Mutex<Vec<StandingApproval>>>,
    signals: InProcessToolApprovalSignals,
}

impl InMemoryToolApprovalStore {
    /// An empty store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The signals its resolutions wake.
    #[must_use]
    pub fn signals(&self) -> InProcessToolApprovalSignals {
        self.signals.clone()
    }

    /// Every approval, in no particular order.
    #[must_use]
    pub fn all(&self) -> Vec<ToolApproval> {
        self.rows
            .lock()
            .expect("tool approvals poisoned")
            .values()
            .cloned()
            .collect()
    }
}

impl ToolApprovalStore for InMemoryToolApprovalStore {
    async fn insert(&self, approval: &ToolApproval) -> Result<(), EgressError> {
        self.rows
            .lock()
            .expect("tool approvals poisoned")
            .insert(approval.id, approval.clone());
        Ok(())
    }

    async fn resolve(
        &self,
        id: ToolApprovalId,
        status: ToolApprovalStatus,
        resolved_by: Option<&MacroUserIdStr<'static>>,
        remembered: bool,
    ) -> Result<Option<ToolApproval>, EgressError> {
        let resolved = {
            let mut rows = self.rows.lock().expect("tool approvals poisoned");
            let Some(row) = rows.get_mut(&id).filter(|row| row.status.is_pending()) else {
                return Ok(None);
            };
            row.status = status;
            row.resolved_by = resolved_by.cloned();
            row.remembered = remembered;
            row.clone()
        };
        self.signals.notify(id);
        Ok(Some(resolved))
    }

    async fn get(&self, id: ToolApprovalId) -> Result<Option<ToolApproval>, EgressError> {
        Ok(self
            .rows
            .lock()
            .expect("tool approvals poisoned")
            .get(&id)
            .cloned())
    }

    async fn pending_for_request(
        &self,
        session: AgentSessionId,
        request_id: &serde_json::Value,
    ) -> Result<Option<ToolApprovalId>, EgressError> {
        Ok(self
            .rows
            .lock()
            .expect("tool approvals poisoned")
            .values()
            .find(|row| {
                row.session == session && row.request_id == *request_id && row.status.is_pending()
            })
            .map(|row| row.id))
    }

    async fn pending_for_session(
        &self,
        session: AgentSessionId,
    ) -> Result<Vec<ToolApprovalId>, EgressError> {
        Ok(self
            .rows
            .lock()
            .expect("tool approvals poisoned")
            .values()
            .filter(|row| row.session == session && row.status.is_pending())
            .map(|row| row.id)
            .collect())
    }

    async fn remember(&self, standing: &StandingApproval) -> Result<(), EgressError> {
        let mut all = self.standing.lock().expect("standing approvals poisoned");
        let same = |held: &StandingApproval| {
            held.session == standing.session
                && held.user == standing.user
                && held.server_slug == standing.server_slug
                && held.tool_name == standing.tool_name
        };
        if !all.iter().any(same) {
            all.push(standing.clone());
        }
        Ok(())
    }

    async fn is_standing(
        &self,
        session: AgentSessionId,
        user: &MacroUserIdStr<'static>,
        server_slug: &str,
        tool: &str,
    ) -> Result<bool, EgressError> {
        Ok(self
            .standing
            .lock()
            .expect("standing approvals poisoned")
            .iter()
            .any(|standing| standing.covers(session, user, server_slug, tool)))
    }

    async fn pending_covered_by(
        &self,
        standing: &StandingApproval,
    ) -> Result<Vec<ToolApprovalId>, EgressError> {
        Ok(self
            .rows
            .lock()
            .expect("tool approvals poisoned")
            .values()
            .filter(|row| {
                row.status.is_pending()
                    && row.requested_by.as_ref().is_some_and(|user| {
                        standing.covers(row.session, user, &row.server_slug, &row.tool_name)
                    })
            })
            .map(|row| row.id)
            .collect())
    }
}
