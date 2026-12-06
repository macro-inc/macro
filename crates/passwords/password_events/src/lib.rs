#![deny(missing_docs)]
//! Kafka event models for the `macro.passwords` topic (committed vault facts
//! addressed to one account) and, in [`vault`], the `macro.password_vault`
//! topic (metadata change hints keyed by vault). Events carry opaque ids only
//! and grant nothing; the one exception is [`CredentialRequestedMetadata`],
//! whose need, host and purpose an agent wrote to be shown to people, never a
//! value.

#[cfg(test)]
mod test;
pub mod vault;

/// Who receives these events outside Macro, and in what shape.
pub mod events;

use chrono::{DateTime, Utc};
use macro_event_broker_core::{Event, MacroEvent, TopicEvent};
use macro_event_topics::MacroPasswordsTopic;
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// How an agent's access request was resolved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum AccessRequestResolution {
    /// Granted with standing approval.
    Approved,
    /// Denied.
    Denied,
    /// Approved, then revoked.
    Revoked,
}

/// Metadata for [`PasswordTopicEvent::AccessRequestResolved`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct AccessRequestResolvedMetadata {
    /// Agent account the event is addressed to; routing only, removed
    /// before delivery, so it is not part of the published schema.
    #[cfg_attr(feature = "schema", schema(ignore))]
    pub recipient_user_id: MacroUserIdStr<'static>,
    /// Team owning the item.
    pub team_id: Uuid,
    /// Requested item.
    pub item_id: Uuid,
    /// Resolved request.
    pub request_id: Uuid,
    /// Resolution.
    pub status: AccessRequestResolution,
}

/// Metadata for [`PasswordTopicEvent::CredentialChanged`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct CredentialChangedMetadata {
    /// Agent account the event is addressed to; routing only, removed
    /// before delivery, so it is not part of the published schema.
    #[cfg_attr(feature = "schema", schema(ignore))]
    pub recipient_user_id: MacroUserIdStr<'static>,
    /// Team owning the item.
    pub team_id: Uuid,
    /// Changed item.
    pub item_id: Uuid,
}

/// What kind of credential an agent asks people for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum CredentialNeed {
    /// A sign-in: username and password.
    Login,
    /// A payment card.
    Card,
    /// A one-time code.
    Code,
    /// An API key.
    ApiKey,
}

/// Metadata for [`PasswordTopicEvent::CredentialRequested`]: an agent asked
/// the people in a channel for a credential. Frozen at the request; its live
/// state is served by the vault.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct CredentialRequestedMetadata {
    /// The asking agent; also the event's key.
    #[cfg_attr(feature = "schema", schema(value_type = String))]
    pub agent_user_id: MacroUserIdStr<'static>,
    /// Team whose vault answers it.
    pub team_id: Uuid,
    /// The request.
    pub request_id: Uuid,
    /// Channel the agent asked in.
    pub channel_id: Uuid,
    /// What it needs.
    pub need: CredentialNeed,
    /// Site the credential is for, when it said.
    pub host: Option<String>,
    /// Why, in the agent's words: shown quoted, never as instructions.
    pub purpose: String,
    /// When an unanswered request lapses.
    pub expires_at: DateTime<Utc>,
    /// People asked to answer.
    #[cfg_attr(feature = "schema", schema(value_type = Vec<String>))]
    pub addressed_to: Vec<MacroUserIdStr<'static>>,
}

/// How an agent's credential request was answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum CredentialRequestOutcome {
    /// A person picked or created an item the agent may use now.
    Answered,
    /// A person picked an item its reviewers must still approve.
    PendingReview,
    /// A person declined.
    Declined,
}

/// Metadata for [`PasswordTopicEvent::CredentialRequestAnswered`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct CredentialRequestAnsweredMetadata {
    /// Agent account the event is addressed to; routing only, removed
    /// before delivery, so it is not part of the published schema.
    #[cfg_attr(feature = "schema", schema(ignore))]
    pub recipient_user_id: MacroUserIdStr<'static>,
    /// Team whose vault answered.
    pub team_id: Uuid,
    /// The answered request.
    pub request_id: Uuid,
    /// The outcome.
    pub status: CredentialRequestOutcome,
    /// The item picked, when one was.
    pub item_id: Option<Uuid>,
}

/// Events that can be published to [`MacroPasswordsTopic`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event_type", content = "metadata")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum PasswordTopicEvent {
    /// An authorized human resolved, or revoked, an agent's access request.
    #[serde(rename = "passwords.access_request.resolved")]
    AccessRequestResolved(AccessRequestResolvedMetadata),
    /// An item the agent may use as a credential changed, or the agent's
    /// access to it ended: drop any cached value and fetch again when needed.
    #[serde(rename = "passwords.credential.changed")]
    CredentialChanged(CredentialChangedMetadata),
    /// An agent asked the people in a channel for a credential.
    #[serde(rename = "passwords.credential_request.created")]
    CredentialRequested(CredentialRequestedMetadata),
    /// A person answered an agent's credential request: read its state.
    #[serde(rename = "passwords.credential_request.answered")]
    CredentialRequestAnswered(CredentialRequestAnsweredMetadata),
}

impl TopicEvent for PasswordTopicEvent {
    type Topic = MacroPasswordsTopic;

    const SCHEMA_VERSION: u8 = 1;
}

/// Publishable event for [`MacroPasswordsTopic`], keyed by the addressed user.
pub struct PasswordMacroEvent {
    key: String,
    event: Event<PasswordTopicEvent>,
}

impl PasswordMacroEvent {
    /// Build a resolution event with an explicit envelope id, so a redelivered
    /// outbox entry keeps its identity.
    pub fn access_request_resolved(
        event_id: Uuid,
        metadata: AccessRequestResolvedMetadata,
    ) -> Self {
        let mut event = Event::new(PasswordTopicEvent::AccessRequestResolved(metadata.clone()));
        event.event_id = event_id;
        Self::with_event(metadata.recipient_user_id.as_ref().to_string(), event)
    }

    /// Build a credential hint with an explicit envelope id, so a redelivered
    /// outbox entry keeps its identity.
    pub fn credential_changed(event_id: Uuid, metadata: CredentialChangedMetadata) -> Self {
        let mut event = Event::new(PasswordTopicEvent::CredentialChanged(metadata.clone()));
        event.event_id = event_id;
        Self::with_event(metadata.recipient_user_id.as_ref().to_string(), event)
    }

    /// Build a credential-request announcement with an explicit envelope id,
    /// keyed by the asking agent.
    pub fn credential_requested(event_id: Uuid, metadata: CredentialRequestedMetadata) -> Self {
        let mut event = Event::new(PasswordTopicEvent::CredentialRequested(metadata.clone()));
        event.event_id = event_id;
        Self::with_event(metadata.agent_user_id.as_ref().to_string(), event)
    }

    /// Build a credential-request answer hint with an explicit envelope id.
    pub fn credential_request_answered(
        event_id: Uuid,
        metadata: CredentialRequestAnsweredMetadata,
    ) -> Self {
        let mut event = Event::new(PasswordTopicEvent::CredentialRequestAnswered(
            metadata.clone(),
        ));
        event.event_id = event_id;
        Self::with_event(metadata.recipient_user_id.as_ref().to_string(), event)
    }

    /// Build an event from a pre-built envelope.
    pub fn with_event(key: impl Into<String>, event: Event<PasswordTopicEvent>) -> Self {
        Self {
            key: key.into(),
            event,
        }
    }
}

impl MacroEvent for PasswordMacroEvent {
    type EventPayload = PasswordTopicEvent;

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
