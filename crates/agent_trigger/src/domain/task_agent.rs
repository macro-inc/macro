//! A task's Agent changing stops the agent it no longer has: replacing agent
//! A with B stops A's running session (the assignment then starts B), and
//! clearing the field stops whichever is running.

use std::sync::Arc;

use agent_session::domain::assignment_sessions::AssignmentSessionRepo;
use agent_session::domain::tool_actions::{SessionAction, SessionActionError, SessionActions};
use bot_id::{BotId, BotIdStr};
use model_owner::Owner;
use models_properties::{EntityType, service::property_value::PropertyValue};
use properties::domain::events::{EntityPropertyDeletedMetadata, EntityPropertyUpdatedMetadata};
use system_properties::SystemPropertyKey;

use super::processing::ProcessMessageEventError;

#[cfg(test)]
mod test;

/// A task's Agent now names `agent`, or nobody.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskAgentChanged {
    /// The task.
    pub task_id: String,
    /// The agent the task has now.
    pub agent: Option<BotId>,
}

impl TaskAgentChanged {
    /// A write of a task's Agent, unless it saved the value it already had.
    pub fn from_update(updated: &EntityPropertyUpdatedMetadata) -> Option<Self> {
        if updated.entity_type != EntityType::Task
            || updated.property_definition_id != SystemPropertyKey::AGENT_UUID
        {
            return None;
        }
        if updated.previous_value.is_some() && updated.value == updated.previous_value {
            return None;
        }
        Some(Self {
            task_id: updated.entity_id.clone(),
            agent: agent_in(updated.value.as_ref()),
        })
    }

    /// The task's Agent was removed altogether.
    pub fn from_delete(deleted: &EntityPropertyDeletedMetadata) -> Option<Self> {
        (deleted.entity_type == EntityType::Task
            && deleted.property_definition_id == SystemPropertyKey::AGENT_UUID)
            .then(|| Self {
                task_id: deleted.entity_id.clone(),
                agent: None,
            })
    }
}

/// The agent an Agent value names. It holds one user reference at most.
pub fn agent_in(value: Option<&PropertyValue>) -> Option<BotId> {
    let Some(PropertyValue::EntityRef(references)) = value else {
        return None;
    };
    references
        .iter()
        .filter(|reference| reference.entity_type == EntityType::User)
        .find_map(|reference| BotIdStr::parse_from_str(&reference.entity_id).ok())
        .map(|bot| bot.bot_id())
}

/// Stops the sessions of agents a task no longer has.
pub struct ReplacedAgentStopper<Sessions> {
    sessions: Sessions,
    actions: Arc<dyn SessionActions>,
}

impl<Sessions: AssignmentSessionRepo> ReplacedAgentStopper<Sessions> {
    /// Read running assignment sessions from `sessions`; stop them through
    /// the harness that runs them.
    pub fn new(sessions: Sessions, actions: Arc<dyn SessionActions>) -> Self {
        Self { sessions, actions }
    }

    /// Stop every session an assignment of the task started for an agent
    /// other than the one it has now. Each stop is sent as the session's
    /// owner, the person whose assignment started it. A session its owner may
    /// no longer control is left; an unconfirmed stop is retried.
    #[tracing::instrument(
        skip_all,
        fields(task_id = %change.task_id, stopped = tracing::field::Empty)
    )]
    pub async fn stop(&self, change: &TaskAgentChanged) -> Result<(), ProcessMessageEventError> {
        let running = self
            .sessions
            .running_assignment_sessions(&change.task_id, change.agent)
            .await?;
        let mut stopped = 0_usize;
        for session in running {
            let Owner::User(owner) = session.owner else {
                tracing::warn!(
                    session_id = %session.id,
                    "assignment session has no person to stop it as"
                );
                continue;
            };
            match self
                .actions
                .execute(owner, session.id.as_uuid(), SessionAction::Stop)
                .await
            {
                Ok(_) => stopped += 1,
                Err(error @ (SessionActionError::Forbidden | SessionActionError::Rejected)) => {
                    tracing::warn!(
                        error = ?error,
                        session_id = %session.id,
                        bot_id = %session.bot_id,
                        "replaced agent's session refused the stop"
                    );
                }
                Err(error @ SessionActionError::Unconfirmed) => {
                    return Err(ProcessMessageEventError::StopSession(error));
                }
            }
        }
        tracing::Span::current().record("stopped", stopped);
        Ok(())
    }
}
