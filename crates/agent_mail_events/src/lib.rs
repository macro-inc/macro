#![deny(missing_docs)]
//! Kafka event models for the `macro.agent_mail` topic: facts about an agent
//! teammate's own mailbox, keyed by that agent's account. `mail.received` is
//! for the agent; `mail.changed` is a hint for the web app's live view of the
//! mailbox and never reaches the agent. Events carry opaque ids only: never a
//! sender, subject or body, which are untrusted mail read through the mailbox.

#[cfg(test)]
mod test;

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
    /// The domain the agent said it expects mail from (its sign-up's code,
    /// say), when only that let this automated mail wake it; absent
    /// otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_from_domain: Option<String>,
    /// The W3C `traceparent` of the delivery that noticed the mail, so the
    /// agent's handling joins that trace. Telemetry only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub traceparent: Option<String>,
}

/// Metadata for [`AgentMailTopicEvent::Changed`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MailChangedMetadata {
    /// Agent account the mailbox belongs to; routing only.
    pub recipient_user_id: MacroUserIdStr<'static>,
    /// Each message whose mailbox index entry was created, changed or
    /// removed, as the mailbox names it.
    pub message_ids: Vec<String>,
}

/// Events that can be published to [`MacroAgentMailTopic`]. Its published
/// webhook schema is [`AgentMailWebhookEvent`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event_type", content = "metadata")]
pub enum AgentMailTopicEvent {
    /// Mail arrived in an agent teammate's mailbox and passed the screen
    /// for automated and high-risk mail.
    #[serde(rename = "mail.received")]
    Received(MailReceivedMetadata),
    /// Entries of an agent teammate's mailbox index were created, changed or
    /// removed: a hint for its team admins' live view, never delivered to the
    /// agent's webhooks or stream.
    #[serde(rename = "mail.changed")]
    Changed(MailChangedMetadata),
}

impl AgentMailTopicEvent {
    /// The agent whose mailbox the event is about.
    #[must_use]
    pub fn recipient_user_id(&self) -> &MacroUserIdStr<'static> {
        match self {
            Self::Received(metadata) => &metadata.recipient_user_id,
            Self::Changed(metadata) => &metadata.recipient_user_id,
        }
    }

    /// The messages whose index entries the event names: the received
    /// message, or the changed ones.
    #[must_use]
    pub fn message_ids(&self) -> Vec<String> {
        match self {
            Self::Received(metadata) => vec![metadata.message_id.clone()],
            Self::Changed(metadata) => metadata.message_ids.clone(),
        }
    }
}

// The agent-facing events of the topic, as webhooks and the stream deliver
// them: `mail.changed` is left out. The schema keeps the published name and
// text, so the SDK and its specs are unchanged.
/// Events that can be published to [`MacroAgentMailTopic`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event_type", content = "metadata")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "schema", schema(as = AgentMailTopicEvent))]
pub enum AgentMailWebhookEvent {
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

    /// A hint that `metadata`'s index entries changed, under a new envelope id.
    pub fn changed(metadata: MailChangedMetadata) -> Self {
        let key = metadata.recipient_user_id.as_ref().to_string();
        Self::with_event(key, Event::new(AgentMailTopicEvent::Changed(metadata)))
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
