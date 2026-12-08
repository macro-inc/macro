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
use super::task_assignment::TaskAssignment;
use macro_event_broker_core::{MacroEvent as _, MacroEventCollection};
use macro_uuid::Uuid;
use messages_core::events::{MessageMacroEvent, MessageTopicEvent};
use properties_core::events::{PropertyMacroEvent, PropertyTopicEvent};

macro_event_broker_core::declare_topics!(MessageTriggerEvents: MessageMacroEvent, PropertyMacroEvent);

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
    /// Newly assigned agents, from a task assignment property update.
    pub assignment: Option<TaskAssignment>,
    /// A task joining a project, which inherits the project's agent when it has
    /// none of its own.
    pub project_task: Option<ProjectTaskAdded>,
    /// The routine run's cascade the record's change was part of, from its
    /// envelope: the sessions it opens keep it.
    pub cascade: Option<agent_attribution::Cascade>,
}

impl DecodedTrigger {
    /// Run the record's work inside its routine run's cascade, so the
    /// session-opening events it publishes carry it on their envelopes. Only
    /// the cascade: the consumer's own writes are not the run's.
    pub async fn in_cascade<F: Future>(&self, work: F) -> F::Output {
        agent_attribution::context::scope_event(
            agent_attribution::context::EventAttribution {
                cascade: self.cascade,
                ..Default::default()
            },
            work,
        )
        .await
    }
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
            cascade: envelope.cascade,
            event_type,
            posted,
            assignment: None,
            project_task: None,
        }
    }
}

fn property_trigger(event: PropertyMacroEvent) -> DecodedTrigger {
    let envelope = event.event();
    let (event_type, assignment, project_task) = match &envelope.event {
        PropertyTopicEvent::EntityPropertyUpdated(updated) => (
            "entity_property.updated",
            TaskAssignment::from_update(envelope.event_id, updated, envelope.agent_correlation_id),
            ProjectTaskAdded::from_update(updated, envelope.agent_correlation_id)
                .map(|added| added.caused_by(envelope.routine_id, envelope.cascade)),
        ),
        PropertyTopicEvent::Created(_) => ("property.created", None, None),
        PropertyTopicEvent::Deleted(_) => ("property.deleted", None, None),
        PropertyTopicEvent::OptionCreated(_) => ("property_option.created", None, None),
        PropertyTopicEvent::OptionUpdated(_) => ("property_option.updated", None, None),
        PropertyTopicEvent::OptionDeleted(_) => ("property_option.deleted", None, None),
        PropertyTopicEvent::EntityPropertyDeleted(_) => ("entity_property.deleted", None, None),
        PropertyTopicEvent::EntityPropertiesCleared(_) => ("entity_properties.cleared", None, None),
    };
    DecodedTrigger {
        event_id: envelope.event_id,
        cascade: envelope.cascade,
        event_type,
        posted: None,
        assignment,
        project_task,
    }
}
