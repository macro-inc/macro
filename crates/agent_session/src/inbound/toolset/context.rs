//! Context resolved from the calling session credential.

use std::sync::Arc;

use crate::domain::{
    model::AgentSessionId, pull_request::SessionPullRequests, session_status::SessionWorkStatus,
    session_task::SessionTasks,
};

/// A session-bound tool context. The caller supplies only the tool arguments.
#[derive(Clone)]
pub struct SessionToolContext {
    /// Shared session operation.
    pub service: Arc<dyn SessionPullRequests>,
    /// The session's task.
    pub tasks: Arc<dyn SessionTasks>,
    /// The session's work status reports.
    pub work_status: Arc<dyn SessionWorkStatus>,
    /// Session resolved from the request credential.
    pub session: AgentSessionId,
    /// The session's page in the Macro app.
    pub session_url: String,
}
