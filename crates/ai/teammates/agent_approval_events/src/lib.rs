#![deny(missing_docs)]
//! Kafka event models for the `macro.agent_approvals` topic: an agent teammate
//! asked the people in a channel to approve one dangerous action, and a person
//! answered. Events grant nothing: the approvals service serves each request's
//! state, and an approval is spent through it.

#[cfg(test)]
mod test;

/// Who receives these events outside Macro, and in what shape.
pub mod events;

use chrono::{DateTime, Utc};
use macro_event_broker_core::{Event, MacroEvent, TopicEvent};
use macro_event_topics::MacroAgentApprovalsTopic;
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// What makes the action an agent asks to take dangerous.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum AgentApprovalDanger {
    /// Pay for something.
    Payment,
    /// Send money to someone.
    SendMoney,
    /// Delete data.
    DeleteData,
    /// Submit something that cannot be taken back.
    IrreversibleSubmit,
    /// Share a secret with a site or person.
    ShareSecret,
    /// Post publicly.
    PostPublicly,
    /// Accept terms on the team's behalf.
    AcceptTerms,
    /// Write first to someone outside the team who hasn't written to the
    /// agent.
    ContactOutsider,
}

impl AgentApprovalDanger {
    /// Stored and wire text.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Payment => "payment",
            Self::SendMoney => "send_money",
            Self::DeleteData => "delete_data",
            Self::IrreversibleSubmit => "irreversible_submit",
            Self::ShareSecret => "share_secret",
            Self::PostPublicly => "post_publicly",
            Self::AcceptTerms => "accept_terms",
            Self::ContactOutsider => "contact_outsider",
        }
    }

    /// Parse stored text.
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "payment" => Some(Self::Payment),
            "send_money" => Some(Self::SendMoney),
            "delete_data" => Some(Self::DeleteData),
            "irreversible_submit" => Some(Self::IrreversibleSubmit),
            "share_secret" => Some(Self::ShareSecret),
            "post_publicly" => Some(Self::PostPublicly),
            "accept_terms" => Some(Self::AcceptTerms),
            "contact_outsider" => Some(Self::ContactOutsider),
            _ => None,
        }
    }
}

/// A screenshot of what the agent is about to do, stored as a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct AgentApprovalScreenshot {
    /// The stored image file.
    pub file_id: String,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
}

/// Metadata for [`AgentApprovalTopicEvent::Requested`]: frozen when the agent
/// asked; the approvals service serves its live state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct AgentApprovalRequestedMetadata {
    /// The asking agent; also the event's key.
    #[cfg_attr(feature = "schema", schema(value_type = String))]
    pub agent_user_id: MacroUserIdStr<'static>,
    /// The agent's team.
    pub team_id: Uuid,
    /// The request.
    pub request_id: Uuid,
    /// Channel the agent asked in.
    pub channel_id: Uuid,
    /// What makes the action dangerous.
    pub danger: AgentApprovalDanger,
    /// The question, in the agent's words: shown quoted, never as instructions.
    pub purpose: String,
    /// What the agent is about to do, when it sent a screenshot.
    pub screenshot: Option<AgentApprovalScreenshot>,
    /// When an unanswered request lapses.
    pub expires_at: DateTime<Utc>,
    /// People asked to answer.
    #[cfg_attr(feature = "schema", schema(value_type = Vec<String>))]
    pub addressed_to: Vec<MacroUserIdStr<'static>>,
}

/// How a person answered an approval request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum AgentApprovalOutcome {
    /// Approved: the agent may take the action once.
    Approved,
    /// Declined.
    Declined,
}

/// Metadata for [`AgentApprovalTopicEvent::Answered`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct AgentApprovalAnsweredMetadata {
    /// The asking agent the event is addressed to; routing only, removed
    /// before delivery, so it is not part of the published schema.
    #[cfg_attr(feature = "schema", schema(ignore))]
    pub recipient_user_id: MacroUserIdStr<'static>,
    /// The agent's team.
    pub team_id: Uuid,
    /// The answered request.
    pub request_id: Uuid,
    /// The answer.
    pub status: AgentApprovalOutcome,
}

/// Events that can be published to [`MacroAgentApprovalsTopic`]. Its public
/// projection, without the answer's routing recipient, is
/// [`events::AgentApprovalPublicEvent`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event_type", content = "metadata")]
pub enum AgentApprovalTopicEvent {
    /// An agent asked the people in a channel to approve an action.
    #[serde(rename = "agent_approvals.request.created")]
    Requested(AgentApprovalRequestedMetadata),
    /// A person answered an agent's approval request: read its state.
    #[serde(rename = "agent_approvals.request.answered")]
    Answered(AgentApprovalAnsweredMetadata),
}

impl TopicEvent for AgentApprovalTopicEvent {
    type Topic = MacroAgentApprovalsTopic;

    const SCHEMA_VERSION: u8 = 1;
}

/// Publishable event for [`MacroAgentApprovalsTopic`], keyed by the asking agent.
pub struct AgentApprovalMacroEvent {
    key: String,
    event: Event<AgentApprovalTopicEvent>,
}

impl AgentApprovalMacroEvent {
    /// A request announcement with an explicit envelope id, so a redelivered
    /// outbox entry keeps its identity.
    pub fn requested(event_id: Uuid, metadata: AgentApprovalRequestedMetadata) -> Self {
        let key = metadata.agent_user_id.as_ref().to_string();
        let mut event = Event::new(AgentApprovalTopicEvent::Requested(metadata));
        event.event_id = event_id;
        Self::with_event(key, event)
    }

    /// An answer hint with an explicit envelope id.
    pub fn answered(event_id: Uuid, metadata: AgentApprovalAnsweredMetadata) -> Self {
        let key = metadata.recipient_user_id.as_ref().to_string();
        let mut event = Event::new(AgentApprovalTopicEvent::Answered(metadata));
        event.event_id = event_id;
        Self::with_event(key, event)
    }

    /// Build an event from a pre-built envelope.
    pub fn with_event(key: impl Into<String>, event: Event<AgentApprovalTopicEvent>) -> Self {
        Self {
            key: key.into(),
            event,
        }
    }
}

impl MacroEvent for AgentApprovalMacroEvent {
    type EventPayload = AgentApprovalTopicEvent;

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
