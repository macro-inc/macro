//! Request and response bodies of the agent mailbox routes.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::domain::models::{AgentMailboxError, MailboxSetup, VendorMode};
use crate::domain::service::MailboxAddress;
use crate::domain::snapshots::MailSnapshotId;

/// Shown with every mailbox a fake provider serves, so nobody mistakes it for real mail.
pub const FAKE_VENDOR_NOTICE: &str = "fake vendor, not live";

/// Why a request was refused, stable for callers to match on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, strum::Display)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum AgentMailboxErrorCode {
    /// The message is not in the caller's mailbox. `404`.
    NotFound,
    /// Only agent teammates have mailboxes. `403`.
    NotAnAgent,
    /// The agent is not a participant of the channel it named. `403`.
    NotInChannel,
    /// The mailbox's queue of sends past the caps is full: cancel a queued
    /// send or wait for it to drain. `429`.
    SendQueueFull,
    /// The queued send is being sent now and can no longer be cancelled. `409`.
    SendInProgress,
    /// The agent holds as many open mail expectations as it may: wait for
    /// one to close. `429`.
    TooManyExpectations,
    /// A malformed request. `400`.
    Invalid,
    /// The provider refused the request. `502`.
    ProviderRejected,
    /// The provider is unavailable; retry with the same key. `503`.
    ProviderUnavailable,
    /// Macro failed. `500`.
    Internal,
}

impl AgentMailboxErrorCode {
    /// The code for a service error.
    #[must_use]
    pub fn of(error: &AgentMailboxError) -> Self {
        match error {
            AgentMailboxError::NotFound => Self::NotFound,
            AgentMailboxError::NotAnAgent => Self::NotAnAgent,
            AgentMailboxError::NotInChannel => Self::NotInChannel,
            AgentMailboxError::QueueFull => Self::SendQueueFull,
            AgentMailboxError::SendInProgress => Self::SendInProgress,
            AgentMailboxError::TooManyExpectations => Self::TooManyExpectations,
            AgentMailboxError::Invalid(_) => Self::Invalid,
            AgentMailboxError::Rejected => Self::ProviderRejected,
            AgentMailboxError::Unavailable | AgentMailboxError::MailboxLimit => {
                Self::ProviderUnavailable
            }
            AgentMailboxError::Internal(_) | AgentMailboxError::KeyRefused => Self::Internal,
        }
    }
}

/// An error answer.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct AgentMailboxErrorBody {
    /// Why.
    pub code: AgentMailboxErrorCode,
    /// What happened, for the agent or person reading it.
    pub message: String,
}

/// The caller's mailbox, with the fake-provider notice when there is one.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct AgentMailboxResponse {
    /// The mailbox's email address.
    pub address: String,
    /// Whether the provider behind it is real.
    pub vendor_mode: VendorMode,
    /// `"fake vendor, not live"` when a fake provider serves this deployment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notice: Option<String>,
}

impl From<MailboxAddress> for AgentMailboxResponse {
    fn from(mailbox: MailboxAddress) -> Self {
        let notice = match mailbox.vendor_mode {
            VendorMode::Live => None,
            VendorMode::Fake => Some(FAKE_VENDOR_NOTICE.to_owned()),
        };
        Self {
            address: mailbox.address,
            vendor_mode: mailbox.vendor_mode,
            notice,
        }
    }
}

/// The agent's mailbox as it stands, for team_agents' read-only view.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct ExistingAgentMailboxResponse {
    /// The mailbox's address; null while the agent has none.
    pub address: Option<String>,
    /// `"fake vendor, not live"` when a fake provider serves the mailbox.
    pub notice: Option<String>,
    /// Where making the mailbox stands: `ready`, `pending` (being made), or
    /// `failed` with the reason and when it is tried again.
    pub setup: MailboxSetup,
}

impl ExistingAgentMailboxResponse {
    /// The agent's mailbox, if it has one, and its setup.
    #[must_use]
    pub fn new(mailbox: Option<MailboxAddress>, setup: MailboxSetup) -> Self {
        match mailbox {
            Some(mailbox) => {
                let mailbox = AgentMailboxResponse::from(mailbox);
                Self {
                    address: Some(mailbox.address),
                    notice: mailbox.notice,
                    setup,
                }
            }
            None => Self {
                address: None,
                notice: None,
                setup,
            },
        }
    }
}

/// A new message from the agent's mailbox.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct SendAgentMessageRequest {
    /// Retry-stable: repeating a send with the same key sends once.
    pub idempotency_key: Uuid,
    /// Recipients, 1 to 20 with `cc`.
    pub to: Vec<String>,
    /// Copied recipients.
    #[serde(default)]
    pub cc: Vec<String>,
    /// Subject line.
    pub subject: String,
    /// Plain-text body.
    pub text_body: String,
}

/// Mail the agent expects: automated mail from `fromDomain` or a subdomain
/// of it wakes the agent until `until`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct ExpectMailRequest {
    /// The sender's domain, such as `example.com`; a leading `www.` is dropped.
    pub from_domain: String,
    /// When to stop expecting it; at most an hour from now, and later
    /// times are cut to that.
    pub until: chrono::DateTime<chrono::Utc>,
}

/// A reply from the agent's mailbox.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct ReplyAgentMessageRequest {
    /// Retry-stable: repeating a reply with the same key sends once.
    pub idempotency_key: Uuid,
    /// Plain-text body.
    pub text_body: String,
}

/// Snapshot a message in the agent's own mailbox for a channel card.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct CreateMailSnapshotRequest {
    /// The message, by the id the agent's mailbox gives it.
    pub message_id: String,
    /// The channel the card goes to; the agent must be in it.
    pub channel_id: Uuid,
}

/// The snapshot taken, or the one taken before for the same message and
/// channel.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct MailSnapshotCreated {
    /// Its id.
    pub snapshot_id: MailSnapshotId,
}
