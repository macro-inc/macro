#![deny(missing_docs)]
//! Kafka event models for the `macro.agent_mail` topic: facts about an agent
//! teammate's own mailbox, addressed to that agent's account. Events carry
//! opaque ids only: never a sender, subject or body, which are untrusted mail
//! the agent reads through its mailbox.

#[cfg(test)]
mod test;

/// Who receives these events outside Macro, and in what shape.
pub mod events;

use chrono::{DateTime, Utc};
use macro_event_broker::{Event, MacroEvent, TopicEvent};
use macro_event_topics::MacroAgentMailTopic;
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// The mail provider's prompt-injection verdict on a message. Advisory: it
/// is pattern-based, and a message rated `none` is still untrusted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum InjectionRisk {
    /// Nothing matched.
    None,
    /// Weak matches.
    Low,
    /// Several or stronger matches.
    Medium,
    /// Strong matches.
    High,
}

/// Metadata for [`AgentMailTopicEvent::Received`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct MailReceivedMetadata {
    /// Agent account the mailbox belongs to; routing only, removed before
    /// delivery, so it is not part of the published schema.
    #[cfg_attr(feature = "schema", schema(ignore))]
    pub recipient_user_id: MacroUserIdStr<'static>,
    /// The message, as the agent's mailbox names it (`readMyEmail`).
    pub message_id: String,
    /// When the mailbox received it.
    pub received_at: DateTime<Utc>,
    /// The provider's prompt-injection verdict.
    pub injection_risk: InjectionRisk,
    /// The W3C `traceparent` of the delivery that noticed the mail, so the
    /// agent's handling joins that trace. Telemetry only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub traceparent: Option<String>,
}

/// Events that can be published to [`MacroAgentMailTopic`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event_type", content = "metadata")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum AgentMailTopicEvent {
    /// Mail arrived in an agent teammate's mailbox and passed the screen
    /// for automated and high-risk mail.
    #[serde(rename = "mail.received")]
    Received(MailReceivedMetadata),
}

impl TopicEvent for AgentMailTopicEvent {
    type Topic = MacroAgentMailTopic;

    const SCHEMA_VERSION: u8 = 1;
}

/// Publishable event for [`MacroAgentMailTopic`], keyed by the addressed agent.
pub struct AgentMailMacroEvent {
    key: String,
    event: Event<AgentMailTopicEvent>,
}

impl AgentMailMacroEvent {
    /// A received-mail event with an explicit envelope id, so a redelivered
    /// outbox entry keeps its identity.
    pub fn received(event_id: Uuid, metadata: MailReceivedMetadata) -> Self {
        let key = metadata.recipient_user_id.as_ref().to_string();
        let mut event = Event::new(AgentMailTopicEvent::Received(metadata));
        event.event_id = event_id;
        Self::with_event(key, event)
    }

    /// Build an event from a pre-built envelope.
    pub fn with_event(key: impl Into<String>, event: Event<AgentMailTopicEvent>) -> Self {
        Self {
            key: key.into(),
            event,
        }
    }
}

impl MacroEvent for AgentMailMacroEvent {
    type EventPayload = AgentMailTopicEvent;

    fn key(&self) -> &str {
        &self.key
    }

    fn event(&self) -> &Event<Self::EventPayload> {
        &self.event
    }

    fn from_event(key: String, event: Event<Self::EventPayload>) -> Self {
        Self::with_event(key, event)
    }
}
