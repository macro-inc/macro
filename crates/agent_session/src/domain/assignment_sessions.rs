//! The sessions agents run for the tasks they were assigned, so a task whose
//! Agent changes can stop the agent it no longer has.

use crate::domain::error::Result;
use crate::domain::model::AgentSessionId;
use bots::domain::models::BotId;
use model_owner::Owner;

/// A session an agent is running because it was assigned a task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunningAssignmentSession {
    /// The session.
    pub id: AgentSessionId,
    /// The agent running it.
    pub bot_id: BotId,
    /// Who owns it: the person whose assignment started it.
    pub owner: Owner,
}

/// Reads the sessions task assignments started.
#[cfg_attr(feature = "test-utils", mockall::automock)]
pub trait AssignmentSessionRepo: Send + Sync + 'static {
    /// Sessions with a turn still under way that an assignment of `task_id`,
    /// set on the task or inherited from its project, started for an agent
    /// other than `keep`.
    fn running_assignment_sessions(
        &self,
        task_id: &str,
        keep: Option<BotId>,
    ) -> impl Future<Output = Result<Vec<RunningAssignmentSession>>> + Send;
}
