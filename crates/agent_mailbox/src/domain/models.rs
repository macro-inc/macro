//! Domain models for agent mailboxes.

use std::collections::BTreeMap;

pub use agent_mail_events::InjectionRisk;
use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

use crate::domain::expectations::ExpectedDomain;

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

/// An agent's ready mailbox address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MailboxAddress {
    /// The agent.
    pub agent: MacroUserIdStr<'static>,
    /// Its mailbox's address.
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, strum::EnumString, strum::Display, strum::AsRefStr)]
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
    /// HTML body as the provider returned it: unsanitized. Never on the
    /// agent's routes, so its context stays text; only the team admins'
    /// read carries it, sanitized ([`OverseenMailMessage`]).
    #[cfg_attr(feature = "wire", serde(skip))]
    pub html_body: Option<String>,
    /// When the provider recorded it.
    pub created_at: Option<DateTime<Utc>>,
    /// The provider's prompt-injection verdict. Advisory: a message rated
    /// `none` is still untrusted.
    pub injection_risk: InjectionRisk,
    /// Its headers by lowercase name, for screening automated mail; never
    /// shown to the agent.
    #[cfg_attr(feature = "wire", serde(skip))]
    pub headers: BTreeMap<String, String>,
    /// How many files it offers as downloads, inline images left out; 0
    /// where the provider lists messages without their files.
    #[cfg_attr(feature = "wire", serde(skip))]
    pub attachment_count: u16,
}

/// One message as the agent's team admins read it: the message with its
/// HTML body, which is untrusted and shown only through the web app's email
/// renderer with remote images blocked.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "wire", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "wire", serde(rename_all = "camelCase"))]
pub struct OverseenMailMessage {
    /// The message, without its HTML body.
    #[cfg_attr(feature = "wire", serde(flatten))]
    pub message: MailMessage,
    /// The HTML body, sanitized as every email body Macro shows is.
    pub html_body: Option<String>,
    /// [`Self::html_body`] with the quoted thread cut off, as the email
    /// view's replyless body is.
    pub replyless_html_body: Option<String>,
}

impl From<MailMessage> for OverseenMailMessage {
    fn from(mut message: MailMessage) -> Self {
        let html_body = message
            .html_body
            .take()
            .filter(|html| !html.trim().is_empty())
            .map(|html| email_utils::sanitize_email_html(&html));
        let replyless_html_body = html_body.as_deref().and_then(|html| {
            email_utils::body_replyless::compute_body_replyless(
                Some(&message.subject),
                Some(html),
                None,
            )
        });
        Self {
            message,
            html_body,
            replyless_html_body,
        }
    }
}

impl MailMessage {
    /// The message with a plain-text body the agent can read. Mail sent only
    /// as HTML (most sign-up and verification mail) has no text part, so its
    /// text body is its HTML's text, with links as footnotes: the code or
    /// link it carries reaches the agent, and the HTML itself still never
    /// does. A text part, when there is one, is kept as it is.
    #[must_use]
    pub fn readable(mut self) -> Self {
        let has_text = self
            .text_body
            .as_deref()
            .is_some_and(|text| !text.trim().is_empty());
        if !has_text {
            let from_html = email_utils::body_parsed::compute_body_parsed(true, &self.html_body)
                .filter(|text| !text.trim().is_empty());
            tracing::Span::current().record("agent_mailbox.text_from_html", from_html.is_some());
            if from_html.is_some() {
                self.text_body = from_html;
            }
        }
        self
    }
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

/// What counting a send against the caps decided.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SendReservation {
    /// Counted now, or already counted by an earlier attempt with this key
    /// within the last day.
    Proceed,
    /// A cap is full until `retry_at`.
    LimitReached {
        /// The earliest time both the hourly and the daily cap fit a send.
        retry_at: DateTime<Utc>,
    },
    /// The key was counted more than a day ago: past the provider's replay
    /// window, so sending under it again could send twice.
    KeyExpired,
}

/// How many sends a mailbox makes in each window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SendLimits {
    /// In any hour.
    pub per_hour: u32,
    /// In any 24 hours.
    pub per_day: u32,
}

/// Where a send stands, on outbound mail.
#[derive(Clone, Copy, Debug, PartialEq, Eq, strum::EnumString, strum::Display, strum::AsRefStr)]
#[strum(serialize_all = "snake_case")]
#[cfg_attr(feature = "wire", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "wire", serde(rename_all = "snake_case"))]
pub enum SendState {
    /// Past a send cap; goes out at its `sendAt`.
    Queued,
    /// Claimed by the relay, which is sending it now; it can no longer be
    /// cancelled.
    Sending,
    /// The provider accepted it.
    Sent,
    /// The provider refused it for good (a reply whose message is gone, say).
    Failed,
}

/// Why a queued send failed for good, as stored: a code, never content.
#[derive(Clone, Copy, Debug, PartialEq, Eq, strum::EnumString, strum::Display, strum::AsRefStr)]
#[strum(serialize_all = "snake_case")]
pub enum SendFailure {
    /// The provider refused it as invalid.
    Rejected,
    /// The message a reply answers is gone.
    NotFound,
    /// Its key was counted over a day ago, past the provider's replay window.
    KeyExpired,
    /// The agent is no longer a seated teammate with teammates on.
    NotAnAgent,
}

/// A send past a cap, accepted and queued.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "wire", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "wire", serde(rename_all = "camelCase"))]
pub struct QueuedSend {
    /// The queued message's id (`queued-…`) until it goes out; cancel it by this.
    pub id: ProviderMessageId,
    /// When it is due to go out.
    pub send_at: DateTime<Utc>,
}

/// What a send or reply came to: sent now, or queued past a cap.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "wire", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "wire", serde(tag = "status", rename_all = "snake_case"))]
pub enum SendOutcome {
    /// The provider accepted it.
    Sent(SentMessage),
    /// A cap is full; it goes out at `sendAt`.
    Queued(QueuedSend),
}

/// A send already made under a key: what a retry with the key answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SendRecord {
    /// Sent, or still queued.
    Outcome(SendOutcome),
    /// Failed for good.
    Failed,
}

/// A send or reply to queue: its index entry (state `queued`, its `send_at`,
/// id `queued-<send_key>`), the key it goes out under, and for a reply the
/// message it answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueueEntry {
    /// The index entry.
    pub message: IndexedMessage,
    /// The provider idempotency key.
    pub send_key: Uuid,
    /// For a reply: the message it answers.
    pub reply_to: Option<ProviderMessageId>,
}

impl QueueEntry {
    /// The id of a queued send until it goes out.
    #[must_use]
    pub fn queued_id(send_key: Uuid) -> ProviderMessageId {
        ProviderMessageId(format!("queued-{send_key}"))
    }
}

/// What cancelling a queued send found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CancelQueued {
    /// It was queued; it is deleted and never goes out.
    Cancelled,
    /// The relay is sending it now; it goes out.
    InProgress,
    /// Not a queued send of the agent's: sent, failed, or never there.
    NotQueued,
}

/// What a queued send sends.
#[derive(Clone, Debug)]
pub enum QueuedMessage {
    /// A new message.
    New(OutgoingMessage),
    /// A reply to `message`.
    Reply {
        /// The message it answers.
        message: ProviderMessageId,
        /// The reply.
        reply: ReplyMessage,
    },
}

/// A queued send the relay claimed, due now (or one whose earlier claim's
/// lease ran out), marked `sending` until it is sent or put back.
#[derive(Clone, Debug)]
pub struct DueSend {
    /// The agent whose mailbox sends it.
    pub agent: MacroUserIdStr<'static>,
    /// The provider's mailbox.
    pub mailbox: ProviderMailboxId,
    /// Its queued id.
    pub id: ProviderMessageId,
    /// The provider idempotency key it goes out under.
    pub send_key: Uuid,
    /// Failed attempts so far.
    pub attempts: u32,
    /// What it sends.
    pub message: QueuedMessage,
}

/// One send cap's use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "wire", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "wire", serde(rename_all = "camelCase"))]
pub struct CapUse {
    /// Sends counted in the window.
    pub used: u32,
    /// Most sends the window holds.
    pub limit: u32,
    /// When the oldest counted send leaves the window; none when none is counted.
    pub resets_at: Option<DateTime<Utc>>,
}

/// The mailbox's queue of sends past the caps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "wire", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "wire", serde(rename_all = "camelCase"))]
pub struct QueueUse {
    /// Sends queued now.
    pub count: u32,
    /// Most sends the queue holds.
    pub limit: u32,
}

/// The mailbox's send caps and queue, as they stand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "wire", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "wire", serde(rename_all = "camelCase"))]
pub struct SendCaps {
    /// Sends in the last hour.
    pub hour: CapUse,
    /// Sends in the last 24 hours.
    pub day: CapUse,
    /// Sends waiting for the caps.
    pub queued: QueueUse,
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
    /// The agent is not a participant of the channel it named.
    #[error("the agent is not a participant of that channel")]
    NotInChannel,
    /// The queued send is being sent now and can no longer be cancelled.
    #[error("the queued send is being sent now and can no longer be cancelled")]
    SendInProgress,
    /// The mailbox's queue of sends past the caps is full.
    #[error("the send queue is full; cancel a queued send or wait for the queue to drain")]
    QueueFull,
    /// The agent holds as many open mail expectations as it may.
    #[error("too many open mail expectations; wait for one to close")]
    TooManyExpectations,
    /// The request is malformed.
    #[error("{0}")]
    Invalid(String),
    /// The provider refused the request.
    #[error("the mail provider refused the request")]
    Rejected,
    /// The provider account has no mailbox left: its plan's cap is full.
    #[error("the mail provider has no mailbox left for this account")]
    MailboxLimit,
    /// The provider refused Macro's key: a deployment fault.
    #[error("the mail provider refused Macro's key")]
    KeyRefused,
    /// The provider is unreachable or throttled; the same request can be retried.
    #[error("the mail provider is unavailable; retry with the same idempotency key")]
    Unavailable,
    /// Something Macro-side failed.
    #[error("internal error")]
    Internal(rootcause::Report),
}

/// What a provider's delivery says arrived: which mailbox and which message.
/// Nothing else in a delivery is trusted or used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MailNotice {
    /// The provider's mailbox.
    pub mailbox: ProviderMailboxId,
    /// The message, read back from the provider before anything acts on it.
    pub message: ProviderMessageId,
}

/// What the screen decided about received mail, before any model sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, strum::EnumString, strum::Display, strum::AsRefStr)]
#[strum(serialize_all = "snake_case")]
pub enum Disposition {
    /// Wake the agent.
    Wake,
    /// Automated mail (auto-replies, bulk, lists, no-reply senders): logged,
    /// no event, no wake.
    Automated,
    /// The provider rated it a high prompt-injection risk: told to the agent
    /// and woken like a `Wake`, so the agent's code (never a model) tells its
    /// owner it was screened out.
    HighRisk,
}

impl Disposition {
    /// Whether the agent hears of the mail: a `mail.received` teammate event
    /// (which wakes its computer) and the Kafka event.
    #[must_use]
    pub fn tells_agent(self) -> bool {
        match self {
            Self::Wake | Self::HighRisk => true,
            Self::Automated => false,
        }
    }
}

/// One received message as the arrivals outbox records it, deduped on
/// (mailbox, message). Mail that [`Disposition::tells_agent`] gets its
/// `mail.received` teammate event (and with it the computer's wake) in the
/// same transaction, and an event id the relay publishes it under.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReceivedMail {
    /// The provider's mailbox.
    pub mailbox: ProviderMailboxId,
    /// The message.
    pub message: ProviderMessageId,
    /// The agent the mailbox belongs to.
    pub agent: MacroUserIdStr<'static>,
    /// When the provider recorded it.
    pub received_at: DateTime<Utc>,
    /// The provider's verdict.
    pub injection_risk: InjectionRisk,
    /// What the screen decided.
    pub disposition: Disposition,
    /// The domain of the expectation that let it wake the agent, when only
    /// that did: the screen alone held it back as automated.
    pub expected_from_domain: Option<ExpectedDomain>,
    /// The W3C `traceparent` of the delivery that noticed it.
    pub traceparent: Option<String>,
}

/// Recorded mail the agent hears of, still to publish as `mail.received` on
/// Kafka (for webhooks, event streams and the admins' live view).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnpublishedMail {
    /// The mail as recorded.
    pub mail: ReceivedMail,
    /// The event's id, the same on every publish attempt and the agent's
    /// catch-up cursor.
    pub event_id: Uuid,
}

/// One message as the mailbox index stores it: what a list shows, and for a
/// single message its body. Its content is untrusted mail.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "wire", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "wire", serde(rename_all = "camelCase"))]
pub struct IndexedMessage {
    /// The provider's id.
    pub message_id: ProviderMessageId,
    /// Its conversation.
    pub thread_id: Option<String>,
    /// Received or sent.
    pub direction: MessageDirection,
    /// Sender address.
    pub from: String,
    /// Recipient addresses.
    pub to: Vec<String>,
    /// Copied addresses.
    pub cc: Vec<String>,
    /// Subject line.
    pub subject: String,
    /// The body's first line, at most [`PREVIEW_CHARS`] characters.
    pub preview: String,
    /// The plain-text body; left out of lists.
    pub text_body: Option<String>,
    /// When it was received or sent.
    pub at: DateTime<Utc>,
    /// The provider's prompt-injection verdict.
    pub injection_risk: InjectionRisk,
    /// On outbound mail: queued, sent or failed. None on inbound mail.
    pub send_state: Option<SendState>,
    /// For a queued send: when it is due to go out.
    pub send_at: Option<DateTime<Utc>>,
}

/// The longest preview, in characters.
pub const PREVIEW_CHARS: usize = 160;

/// A message's preview: the first non-blank line of its body, trimmed, at
/// most [`PREVIEW_CHARS`] characters.
#[must_use]
pub fn preview(body: &str) -> String {
    body.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default()
        .chars()
        .take(PREVIEW_CHARS)
        .collect()
}

impl IndexedMessage {
    /// The index entry for a message read from the provider.
    #[must_use]
    pub fn from_read(message: &MailMessage, at: DateTime<Utc>) -> Self {
        let body = message.text_body.clone();
        Self {
            message_id: message.id.clone(),
            thread_id: message.thread_id.clone(),
            direction: message.direction,
            from: message.from.clone(),
            to: message.to.clone(),
            cc: message.cc.clone(),
            subject: message.subject.clone(),
            preview: preview(body.as_deref().unwrap_or_default()),
            text_body: body,
            at,
            injection_risk: message.injection_risk,
            send_state: match message.direction {
                MessageDirection::Inbound => None,
                MessageDirection::Outbound => Some(SendState::Sent),
            },
            send_at: None,
        }
    }
}

/// Where a page of the mailbox index starts: after this message, newest first.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "wire", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "wire", serde(rename_all = "camelCase"))]
pub struct IndexCursor {
    /// The last listed message's time.
    pub at: DateTime<Utc>,
    /// The last listed message.
    pub message_id: ProviderMessageId,
}

/// A page of the mailbox index, newest first.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "wire", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "wire", serde(rename_all = "camelCase"))]
pub struct IndexPage {
    /// The messages, without bodies.
    pub messages: Vec<IndexedMessage>,
    /// Where the next page starts; none on the last page.
    pub next: Option<IndexCursor>,
}

/// A mailbox whose provider listing has yet to be walked into the index once,
/// claimed by one walker until its lease runs out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MailboxWalk {
    /// The agent that owns it.
    pub agent: MacroUserIdStr<'static>,
    /// The provider mailbox to list.
    pub mailbox: ProviderMailboxId,
}

/// What one walk of a mailbox came to, as its span records it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, strum::AsRefStr)]
#[strum(serialize_all = "snake_case")]
pub enum WalkOutcome {
    /// Every page was read into the index; the mailbox is walked.
    Walked,
    /// The walk stopped at its page limit, with older mail left out of the
    /// index; the mailbox is walked all the same.
    CutShort,
    /// The provider has no such mailbox. Marked walked so it is not
    /// retried forever; logged as an error.
    MailboxGone,
    /// The walk failed; it is retried once its claim's lease runs out.
    Failed,
}

/// What one walker round did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WalkRound {
    /// No mailbox was due.
    NothingDue,
    /// One mailbox was walked, or tried.
    Walked(WalkOutcome),
}

/// Mail that woke, or will wake, the agent, as the agent reads them back to
/// catch up after its event stream was down.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "wire", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "wire", serde(rename_all = "camelCase"))]
pub struct WakeArrival {
    /// The `mail.received` event's id; also the cursor for the next page.
    pub event_id: Uuid,
    /// The message.
    pub message_id: ProviderMessageId,
    /// The domain the agent said it expects mail from, when only that let
    /// this automated mail wake it; absent otherwise.
    #[cfg_attr(
        feature = "wire",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    #[cfg_attr(feature = "inbound", schema(value_type = Option<String>))]
    pub expected_from_domain: Option<ExpectedDomain>,
    /// When the mailbox received it.
    pub received_at: DateTime<Utc>,
    /// The provider's verdict.
    pub injection_risk: InjectionRisk,
}

/// A page of [`WakeArrival`]s, oldest first.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "wire", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "wire", serde(rename_all = "camelCase"))]
pub struct WakeArrivals {
    /// Oldest first.
    pub arrivals: Vec<WakeArrival>,
}

/// How one provider delivery ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, strum::AsRefStr, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum Arrival {
    /// Recorded with this disposition; a `Wake` or `HighRisk` with its
    /// teammate event and wake.
    Recorded(Disposition),
    /// Already recorded by an earlier delivery.
    Duplicate,
    /// No agent mailbox has that provider mailbox.
    UnknownMailbox,
    /// Not inbound mail in that mailbox (an outbound copy, or the provider
    /// reported another mailbox).
    Ignored,
}

/// Why making an agent's mailbox failed, as recorded for its retry and shown
/// to its team admins.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, strum::AsRefStr, strum::IntoStaticStr, strum::EnumString,
)]
#[cfg_attr(feature = "wire", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "wire", serde(rename_all = "snake_case"))]
#[strum(serialize_all = "snake_case")]
pub enum ProvisionFailure {
    /// The provider account has no mailbox left: its plan's cap is full.
    MailboxLimit,
    /// The provider could not be reached or failed.
    ProviderUnavailable,
    /// The provider refused the request.
    Rejected,
    /// The provider refused Macro's key: a deployment fault.
    KeyRefused,
    /// Agent teammates are off for the agent's creator.
    TeammatesOff,
    /// Macro failed.
    Internal,
}

/// A failed attempt to make an agent's mailbox, waiting for its retry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProvisionAttempt {
    /// Why the last attempt failed.
    pub failure: ProvisionFailure,
    /// Attempts so far.
    pub attempts: u32,
    /// When it is tried again.
    pub retry_at: DateTime<Utc>,
}

/// Where an agent teammate's mailbox stands, as its team admins see it.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "wire", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[derive(strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
#[cfg_attr(
    feature = "wire",
    serde(
        tag = "state",
        rename_all = "snake_case",
        rename_all_fields = "camelCase"
    )
)]
pub enum MailboxSetup {
    /// The mailbox exists.
    Ready {
        /// Its address.
        address: String,
    },
    /// The mailbox is being made: no attempt has failed yet.
    Pending,
    /// The last attempt failed; it is tried again at `retry_at`.
    Failed {
        /// Why.
        reason: ProvisionFailure,
        /// Attempts so far.
        attempts: u32,
        /// When it is tried again.
        retry_at: DateTime<Utc>,
    },
}

/// What one reconcile round did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reconciled {
    /// Mailboxes made.
    pub provisioned: usize,
    /// Attempts that failed and wait for a retry.
    pub failed: usize,
    /// Mailboxes of agents no longer seated, released.
    pub released: usize,
    /// Releases that failed; retried next round.
    pub release_failed: usize,
}

/// One mailbox the provider account holds, for operators: ids and times
/// only.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderMailbox {
    /// The provider's id.
    pub id: ProviderMailboxId,
    /// The environment that made it, from its owner tag; `None` for a
    /// mailbox made before mailboxes were tagged.
    pub owner: Option<String>,
    /// When the provider made it.
    pub created_at: Option<DateTime<Utc>>,
    /// How many messages it holds.
    pub message_count: Option<u64>,
}
