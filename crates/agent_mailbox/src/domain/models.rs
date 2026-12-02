//! Domain models for agent mailboxes.

use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

/// The provider's id for a mailbox.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ProviderMailboxId(pub String);

/// The provider's id for one message, as an agent or the provider names it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "wire", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "wire", serde(transparent))]
pub struct ProviderMessageId(pub String);

/// A message id that is not one a provider would issue.
#[derive(Debug, thiserror::Error)]
#[error("a message id is 1 to 128 letters, digits, '.', '_', ':' or '-', with a letter or digit")]
pub struct InvalidMessageId;

impl ProviderMessageId {
    /// Accept a message id a caller passed, checking its shape.
    pub fn parse(value: &str) -> Result<Self, InvalidMessageId> {
        // At least one letter or digit, so no id is `.` or `..`.
        if lazy_regex::regex_is_match!(r"\A[A-Za-z0-9._:-]{1,128}\z", value)
            && value
                .chars()
                .any(|character| character.is_ascii_alphanumeric())
        {
            Ok(Self(value.to_owned()))
        } else {
            Err(InvalidMessageId)
        }
    }
}

/// Role and staff names no agent may take as is: RFC 2142 roles, the
/// addresses a certificate authority mails to prove control of a domain, and
/// names that would pass for Macro staff.
pub const RESERVED_LOCAL_PARTS: &[&str] = &[
    "abuse",
    "admin",
    "administrator",
    "billing",
    "help",
    "helpdesk",
    "hostmaster",
    "info",
    "legal",
    "mailer-daemon",
    "marketing",
    "no-reply",
    "noc",
    "noreply",
    "postmaster",
    "privacy",
    "root",
    "sales",
    "security",
    "ssladmin",
    "ssl-admin",
    "support",
    "sysadmin",
    "team",
    "usenet",
    "uucp",
    "webmaster",
    "www",
];

/// The longest local part Macro asks for, leaving room for a suffix.
pub const MAX_LOCAL_PART_LENGTH: usize = 40;

/// A mailbox local part: lowercase ASCII letters, digits and single `-`
/// between them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalPart(String);

impl LocalPart {
    /// The local part an agent named `name` asks for: its letters and digits,
    /// lowercased, with `-` between words. `None` when nothing usable is left
    /// (the provider then picks one).
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        let words: Vec<String> = name
            .split(|character: char| !character.is_ascii_alphanumeric())
            .filter(|word| !word.is_empty())
            .map(str::to_ascii_lowercase)
            .collect();
        let joined = words.join("-");
        let truncated = joined
            .get(..MAX_LOCAL_PART_LENGTH)
            .unwrap_or(&joined)
            .trim_end_matches('-');
        if truncated.is_empty() {
            return None;
        }
        Some(Self(truncated.to_owned()))
    }

    /// Whether this is a role or staff name no agent may take as is.
    #[must_use]
    pub fn is_reserved(&self) -> bool {
        RESERVED_LOCAL_PARTS.contains(&self.0.as_str())
    }

    /// The same local part with a short suffix, for a taken or reserved name.
    /// The suffix comes from `seed`, so every retry asks for the same address.
    #[must_use]
    pub fn with_suffix(&self, seed: Uuid) -> Self {
        let suffix: String = seed.simple().to_string().chars().take(6).collect();
        Self(format!("{}-{suffix}", self.0))
    }

    /// The local part as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// An agent's mailbox as Macro records it. A row without a provider mailbox
/// is one whose create has not been recorded yet; one not ready still needs
/// its hourly cap.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentMailbox {
    /// The agent's own Macro account, which alone may use the mailbox.
    pub agent: MacroUserIdStr<'static>,
    /// The provider idempotency key of this mailbox's create; every attempt
    /// to create it uses it, and the provider keys of its sends derive from it.
    pub create_key: Uuid,
    /// The provider's mailbox and its address, once created.
    pub provider: Option<ProvisionedMailbox>,
    /// Whether its hourly send cap is set and the agent can use it.
    pub ready: bool,
}

/// A mailbox the provider created.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProvisionedMailbox {
    /// The provider's id.
    pub id: ProviderMailboxId,
    /// Its address.
    pub address: String,
}

/// What Macro asks a provider to create.
#[derive(Clone, Debug)]
pub struct CreateMailbox {
    /// Replays of the same key return the same mailbox.
    pub idempotency_key: Uuid,
    /// The local part to ask for; the provider picks one when absent.
    pub local_part: Option<LocalPart>,
    /// The sender's display name.
    pub display_name: Option<String>,
}

/// Whether a message came in or went out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, strum::EnumString, strum::Display)]
#[strum(serialize_all = "snake_case")]
#[cfg_attr(feature = "wire", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "wire", serde(rename_all = "snake_case"))]
pub enum MessageDirection {
    /// Received by the mailbox.
    Inbound,
    /// Sent from the mailbox.
    Outbound,
}

/// One message as the provider returned it. Its content is untrusted data:
/// nothing in it authorizes anything.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "wire", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "wire", serde(rename_all = "camelCase"))]
pub struct MailMessage {
    /// The provider's id.
    pub id: ProviderMessageId,
    /// The mailbox the provider says holds it; checked against the agent's own.
    #[cfg_attr(feature = "wire", serde(skip))]
    pub mailbox: ProviderMailboxId,
    /// The conversation it belongs to.
    pub thread_id: Option<String>,
    /// In or out.
    pub direction: MessageDirection,
    /// Sender address.
    pub from: String,
    /// Recipient addresses.
    pub to: Vec<String>,
    /// Copied addresses.
    pub cc: Vec<String>,
    /// Subject line.
    pub subject: String,
    /// Plain-text body, when the provider returned one.
    pub text_body: Option<String>,
    /// When the provider recorded it.
    pub created_at: Option<DateTime<Utc>>,
}

/// Which page of messages to list.
#[derive(Clone, Debug, Default)]
pub struct MessagePage {
    /// The provider's cursor from the previous page.
    pub cursor: Option<String>,
    /// At most this many, 1 to 50.
    pub limit: Option<u8>,
}

/// One page of messages.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "wire", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "wire", serde(rename_all = "camelCase"))]
pub struct MessageList {
    /// Newest first.
    pub messages: Vec<MailMessage>,
    /// The cursor for the next page.
    pub next_cursor: Option<String>,
}

/// A new message from the agent.
#[derive(Clone, Debug)]
pub struct OutgoingMessage {
    /// Recipients, 1 to 20 with `cc`.
    pub to: Vec<String>,
    /// Copied recipients.
    pub cc: Vec<String>,
    /// Subject line.
    pub subject: String,
    /// Plain-text body.
    pub text_body: String,
}

/// A reply to a message in the agent's mailbox.
#[derive(Clone, Debug)]
pub struct ReplyMessage {
    /// Plain-text body.
    pub text_body: String,
}

/// A message the provider accepted for delivery.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "wire", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "wire", serde(rename_all = "camelCase"))]
pub struct SentMessage {
    /// The provider's id for it.
    pub id: ProviderMessageId,
    /// Its conversation.
    pub thread_id: Option<String>,
}

/// What counting a send against the daily cap decided.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SendReservation {
    /// Counted now, or already counted by an earlier attempt with this key
    /// within the last day.
    Proceed,
    /// The daily cap is full until `retry_at`.
    LimitReached {
        /// When the oldest counted send leaves the window.
        retry_at: DateTime<Utc>,
    },
    /// The key was counted more than a day ago: past the provider's replay
    /// window, so sending under it again could send twice.
    KeyExpired,
}

/// Whether the provider behind this deployment is real.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "wire", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "wire", serde(rename_all = "snake_case"))]
pub enum VendorMode {
    /// The provider's production API.
    Live,
    /// A local fake standing in for the provider: no real mail moves.
    Fake,
}

/// What can go wrong for a caller of the service.
#[derive(Debug, thiserror::Error)]
pub enum AgentMailboxError {
    /// The message is not in the caller's mailbox.
    #[error("not found")]
    NotFound,
    /// Mailboxes are only for agent accounts.
    #[error("only an agent teammate has a mailbox")]
    NotAnAgent,
    /// A send cap is full.
    #[error("send limit reached; try again after {retry_at}")]
    SendLimit {
        /// When a send fits again.
        retry_at: DateTime<Utc>,
    },
    /// The request is malformed.
    #[error("{0}")]
    Invalid(String),
    /// The provider refused the request.
    #[error("the mail provider refused the request")]
    Rejected,
    /// The provider is unreachable or throttled; the same request can be retried.
    #[error("the mail provider is unavailable; retry with the same idempotency key")]
    Unavailable,
    /// Something Macro-side failed.
    #[error("internal error")]
    Internal(rootcause::Report),
}

/// A provider call billed as the agent's usage, one unit per call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MailCall {
    /// The agent's mailbox was made.
    CreateInbox,
    /// A message sent or replied to.
    Send,
    /// A page of messages listed, or a message read.
    Read,
}
