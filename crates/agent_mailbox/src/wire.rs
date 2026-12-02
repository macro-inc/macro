//! Request and response bodies of the agent mailbox routes.

#[cfg(test)]
mod test;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::domain::models::{
    AgentMailboxError, IndexCursor, IndexPage, IndexedMessage, ProviderMessageId, VendorMode,
};
use crate::domain::service::MailboxAddress;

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
    /// A send cap is full; see `retryAt`. `429`.
    SendLimit,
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
            AgentMailboxError::SendLimit { .. } => Self::SendLimit,
            AgentMailboxError::Invalid(_) => Self::Invalid,
            AgentMailboxError::Rejected => Self::ProviderRejected,
            AgentMailboxError::Unavailable => Self::ProviderUnavailable,
            AgentMailboxError::Internal(_) => Self::Internal,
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
    /// For `send_limit`: when a send fits again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry_at: Option<DateTime<Utc>>,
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
}

impl From<Option<MailboxAddress>> for ExistingAgentMailboxResponse {
    fn from(mailbox: Option<MailboxAddress>) -> Self {
        match mailbox {
            Some(mailbox) => {
                let mailbox = AgentMailboxResponse::from(mailbox);
                Self {
                    address: Some(mailbox.address),
                    notice: mailbox.notice,
                }
            }
            None => Self {
                address: None,
                notice: None,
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

/// A page of the agent's mail from the index, for team_agents' read-only
/// view: newest first, without bodies.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct IndexedMessageList {
    /// Newest first.
    pub messages: Vec<IndexedMessage>,
    /// Pass as `cursor` for the next page; null on the last.
    pub next_cursor: Option<String>,
}

impl From<IndexPage> for IndexedMessageList {
    fn from(page: IndexPage) -> Self {
        Self {
            messages: page.messages,
            next_cursor: page.next.as_ref().map(index_cursor_token),
        }
    }
}

/// A cursor that is not one [`index_cursor_token`] made.
#[derive(Debug, thiserror::Error)]
#[error("invalid cursor")]
pub struct InvalidIndexCursor;

/// An index cursor as an opaque string: the last message's time in
/// microseconds (what Postgres keeps), a dot, and its id.
#[must_use]
pub fn index_cursor_token(cursor: &IndexCursor) -> String {
    format!("{}.{}", cursor.at.timestamp_micros(), cursor.message_id.0)
}

/// The cursor an [`index_cursor_token`] names.
pub fn parse_index_cursor(token: &str) -> Result<IndexCursor, InvalidIndexCursor> {
    let (micros, message_id) = token.split_once('.').ok_or(InvalidIndexCursor)?;
    let at = micros
        .parse::<i64>()
        .ok()
        .and_then(DateTime::from_timestamp_micros)
        .ok_or(InvalidIndexCursor)?;
    let message_id = ProviderMessageId::parse(message_id).map_err(|_| InvalidIndexCursor)?;
    Ok(IndexCursor { at, message_id })
}
