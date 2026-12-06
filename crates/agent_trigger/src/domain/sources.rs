//! The committed-post events a trigger consumer reads, and how each becomes
//! the one shape the trigger evaluates.
//!
//! `message.posted` on `macro.messages` is the source of record: it carries the
//! persisted parent, so a mention in a document discussion routes like one in a
//! channel. Finalized bot replies carry the same candidate on their edit event.
//! The consumer also reads property changes for task assignments,
//! including a task joining a project through its Project property.

#[cfg(test)]
mod test;

use super::processing::TriggerInput;
use super::project_assignment::ProjectTaskAdded;
use super::task_agent::TaskAgentChanged;
use super::task_assignment::TaskAssignment;
use macro_event_broker::{MacroEvent as _, MacroEventCollection};
use macro_uuid::Uuid;
use messages::outbound::broker::{MessageMacroEvent, MessageTopicEvent};
use properties::domain::events::{PropertyMacroEvent, PropertyTopicEvent};

macro_event_broker::declare_topics!(MessageTriggerEvents: MessageMacroEvent, PropertyMacroEvent);

/// A decoded broker record from the trigger source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedTrigger {
    /// Broker event id, for tracing.
    pub event_id: Uuid,
    /// Wire name of the decoded event.
    pub event_type: &'static str,
    /// The committed post, when the record was one; other facts on the topic
    /// carry no trigger.
    pub posted: Option<TriggerInput>,
    /// A task's Agent changing, which stops the agent it no longer has.
    pub agent_change: Option<TaskAgentChanged>,
    /// A newly set task agent, from a write of the task's Agent.
    pub assignment: Option<TaskAssignment>,
    /// A task joining a project, which inherits the project's agents.
    pub project_task: Option<ProjectTaskAdded>,
}

/// A topic collection whose records may carry a committed post.
pub trait TriggerEvents: MacroEventCollection + Send + 'static {
    /// Reduce a decoded record to the post it carries, if any.
    fn into_trigger(self) -> DecodedTrigger;
}

impl TriggerEvents for MessageTriggerEvents {
    fn into_trigger(self) -> DecodedTrigger {
        let event = match self {
            Self::MessageMacroEvent(event) => event,
            Self::PropertyMacroEvent(event) => return property_trigger(event),
        };
        let envelope = event.event();
        let (event_type, posted) = match &envelope.event {
            MessageTopicEvent::Posted(posted) => (
                "message.posted",
                Some(TriggerInput {
                    posted: posted.clone(),
                    channel_type: None,
                }),
            ),
            MessageTopicEvent::Patched(patched) => (
                "message.patched",
                patched.completed_reply.clone().map(|posted| TriggerInput {
                    posted,
                    channel_type: None,
                }),
            ),
            MessageTopicEvent::Deleted(_) => ("message.deleted", None),
            MessageTopicEvent::Mentioned(_) => ("message.mentioned", None),
            MessageTopicEvent::AttachmentCreated(_) => ("message.attachment_created", None),
            MessageTopicEvent::AttachmentRemoved(_) => ("message.attachment_removed", None),
            MessageTopicEvent::ReactionAdded(_) => ("message.reaction_added", None),
            MessageTopicEvent::ReactionRemoved(_) => ("message.reaction_removed", None),
        };
        DecodedTrigger {
            event_id: envelope.event_id,
            event_type,
            posted,
            agent_change: None,
            assignment: None,
            project_task: None,
        }
    }
}

fn property_trigger(event: PropertyMacroEvent) -> DecodedTrigger {
    let envelope = event.event();
    let (event_type, agent_change, assignment, project_task) = match &envelope.event {
        PropertyTopicEvent::EntityPropertyUpdated(updated) => (
            "entity_property.updated",
            TaskAgentChanged::from_update(updated),
            TaskAssignment::from_update(envelope.event_id, updated, envelope.agent_correlation_id),
            ProjectTaskAdded::from_update(updated, envelope.agent_correlation_id),
        ),
        PropertyTopicEvent::Created(_) => ("property.created", None, None, None),
        PropertyTopicEvent::Deleted(_) => ("property.deleted", None, None, None),
        PropertyTopicEvent::OptionCreated(_) => ("property_option.created", None, None, None),
        PropertyTopicEvent::OptionUpdated(_) => ("property_option.updated", None, None, None),
        PropertyTopicEvent::OptionDeleted(_) => ("property_option.deleted", None, None, None),
        PropertyTopicEvent::EntityPropertyDeleted(deleted) => (
            "entity_property.deleted",
            TaskAgentChanged::from_delete(deleted),
            None,
            None,
        ),
        PropertyTopicEvent::EntityPropertiesCleared(_) => {
            ("entity_properties.cleared", None, None, None)
        }
    };
    DecodedTrigger {
        event_id: envelope.event_id,
        event_type,
        posted: None,
        agent_change,
        assignment,
        project_task,
    }
}
