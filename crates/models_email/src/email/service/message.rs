use crate::db;
use crate::email::service::address::ContactInfo;
use crate::email::service::attachment::Attachment;
use crate::email::service::label::{LabelInfo, system_labels};
use crate::service::attachment::{AttachmentDraft, AttachmentForwarded, AttachmentToSend};
use crate::service::body_parsing::body_parsed::{
    get_body_parsed_for_message, get_body_parsed_linkless_for_message,
};
use crate::service::label::Label;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;
use std::collections::HashMap;
use strum::AsRefStr;
use utoipa::ToSchema;
use uuid::Uuid;

/// Known evidence that message data was never accepted; never inferred from HTTP status alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SendRejectionReason {
    /// The provider explicitly refused the envelope or DATA command.
    ProviderRejected,
    /// A bounded connection retry ended before any DATA bytes were submitted.
    ConnectionUnavailable,
}

/// The SMTP command refused before any message body byte was sent.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum SubmissionRefusalPhase {
    /// MAIL FROM was refused.
    Sender,
    /// One RCPT TO was refused; no accepted recipient receives DATA.
    Recipient,
    /// DATA was refused before the body, or advertised capabilities cannot carry it.
    Message,
}

/// Closed SMTP refusal class; neither variant authorizes automatic resubmission.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum SubmissionRefusalClass {
    /// A 4xx reply permits a later deliberate retry.
    Temporary,
    /// A 5xx reply requires correcting the envelope or message.
    Permanent,
}

/// Non-submission evidence without provider text or recipient addresses.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, schemars::JsonSchema,
)]
pub struct SubmissionRefusal {
    /// Which command was refused.
    pub phase: SubmissionRefusalPhase,
    /// Zero-based position in the frozen To, Cc, then Bcc envelope; recipient refusals only.
    pub recipient_index: Option<u16>,
    /// Sanitized SMTP reply class; absent for a local capability/size rejection.
    pub reply_class: Option<SubmissionRefusalClass>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ParsedMessage {
    /// Draft edit generation captured with this message snapshot.
    #[serde(default)]
    pub draft_generation: i32,
    pub db_id: Uuid,
    pub link_id: Uuid,
    pub thread_db_id: Uuid,
    pub subject: Option<String>,
    pub from: Option<ContactInfo>,
    pub to: Vec<ContactInfo>,
    pub cc: Vec<ContactInfo>,
    pub bcc: Vec<ContactInfo>,
    pub labels: Vec<LabelInfo>,
    // contains the html of the message parsed into plaintext, with hyperlinks
    pub body_parsed: Option<String>,
    pub internal_date_ts: Option<DateTime<Utc>>,
}

// same as ParsedMessage except it has body_parsed_linkless instead of body_parsed
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ParsedSearchMessage {
    pub db_id: Uuid,
    pub link_id: Uuid,
    pub thread_db_id: Uuid,
    pub subject: Option<String>,
    pub from: Option<ContactInfo>,
    pub reply_to: Option<String>,
    pub to: Vec<ContactInfo>,
    pub cc: Vec<ContactInfo>,
    pub bcc: Vec<ContactInfo>,
    pub labels: Vec<LabelInfo>,
    // contains the html of the message parsed into plaintext, without hyperlinks
    pub body_parsed_linkless: Option<String>,
    pub internal_date_ts: Option<DateTime<Utc>>,
    /// In Trash or Junk, or gone at the provider, by the message's mailbox
    /// facts: Gmail labels, Outlook folder state and pending organization
    /// commands alike. Search leaves such a message out.
    #[serde(default)]
    pub excluded_from_search: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Message {
    // the uuid we generated for the message in our database
    pub db_id: Uuid,
    // the id the user's provider (i.e. gmail) uses to identify the message
    pub provider_id: Option<String>,
    // the uuid we generated for the message's thread in the database
    pub thread_db_id: Uuid,
    // the id the user's provider (i.e. gmail) uses to identify the thread
    pub provider_thread_id: Option<String>,
    // the db id of the specific message this message is replying to (if any)
    pub replying_to_id: Option<Uuid>,
    /// The globally unique Message-ID header value created by the sender to uniquely identify this email
    /// Used for threading across all providers (In-Reply-To header, References header)
    pub global_id: Option<String>,
    pub link_id: Uuid,
    pub subject: Option<String>,
    pub snippet: Option<String>,
    pub provider_history_id: Option<String>,
    pub internal_date_ts: Option<DateTime<Utc>>,
    pub sent_at: Option<DateTime<Utc>>,
    pub size_estimate: Option<i64>,
    pub is_read: bool,
    pub is_starred: bool,
    pub is_sent: bool,
    pub is_draft: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scheduled_send_time: Option<DateTime<Utc>>,
    pub has_attachments: bool,
    pub from: Option<ContactInfo>,
    pub to: Vec<ContactInfo>,
    pub cc: Vec<ContactInfo>,
    pub bcc: Vec<ContactInfo>,
    pub labels: Vec<Label>,
    pub body_text: Option<String>,
    pub body_html_sanitized: Option<String>,
    pub body_macro: Option<String>,
    pub attachments: Vec<Attachment>,
    /// Uploaded file attachments for the message, if it is a draft
    pub attachments_draft: Vec<AttachmentDraft>,
    /// Forwarded attachments from original messages, if it is a draft
    pub attachments_forwarded: Vec<AttachmentForwarded>,
    pub headers_json: Option<JsonValue>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct MessageWithBodyReplyless {
    #[serde(flatten)]
    pub inner: Message,
    // the message body, without any replies nested underneath.
    pub body_replyless: Option<String>,
}

impl From<Message> for MessageWithBodyReplyless {
    fn from(message: Message) -> Self {
        Self {
            body_replyless: email_utils::body_replyless::compute_body_replyless(
                message.subject.as_deref(),
                message.body_html_sanitized.as_deref(),
                message.body_text.as_deref(),
            ),
            inner: message,
        }
    }
}

impl ParsedMessage {
    /// Preserve the generation read atomically with the message content.
    pub fn with_generation(msg: MessageWithBodyReplyless, draft_generation: i32) -> Self {
        Self {
            draft_generation,
            body_parsed: get_body_parsed_for_message(&msg),
            db_id: msg.inner.db_id,
            link_id: msg.inner.link_id,
            thread_db_id: msg.inner.thread_db_id,
            subject: msg.inner.subject,
            from: msg.inner.from,
            to: msg.inner.to,
            cc: msg.inner.cc,
            bcc: msg.inner.bcc,
            labels: msg
                .inner
                .labels
                .into_iter()
                .map(|l| LabelInfo {
                    provider_id: l.provider_label_id,
                    name: l.name.unwrap_or_default(),
                })
                .collect(),
            internal_date_ts: msg.inner.internal_date_ts,
        }
    }
}

impl From<MessageWithBodyReplyless> for ParsedSearchMessage {
    fn from(msg: MessageWithBodyReplyless) -> Self {
        let reply_to = extract_reply_to(msg.inner.headers_json.as_ref());
        Self {
            body_parsed_linkless: get_body_parsed_linkless_for_message(&msg),
            db_id: msg.inner.db_id,
            link_id: msg.inner.link_id,
            thread_db_id: msg.inner.thread_db_id,
            subject: msg.inner.subject,
            from: msg.inner.from,
            reply_to,
            to: msg.inner.to,
            cc: msg.inner.cc,
            bcc: msg.inner.bcc,
            labels: msg
                .inner
                .labels
                .into_iter()
                .map(|l| LabelInfo {
                    provider_id: l.provider_label_id,
                    name: l.name.unwrap_or_default(),
                })
                .collect(),
            internal_date_ts: msg.inner.internal_date_ts,
            excluded_from_search: false,
        }
    }
}

fn extract_reply_to(headers_json: Option<&JsonValue>) -> Option<String> {
    let headers = headers_json?.as_array()?;
    for header in headers {
        let name = header.get("name")?.as_str()?;
        if name.eq_ignore_ascii_case("Reply-To") {
            return header
                .get("value")
                .and_then(|v| v.as_str())
                .map(|s| s.to_lowercase());
        }
    }
    None
}

/// determine if a message is an inbound message for use in latest_inbound_message_ts
/// - for thread ordering purposes in the FE. (inbox view)
pub fn is_inbound(msg: &Message) -> bool {
    // if it's not in the inbox, don't count it as inbound
    if !msg
        .labels
        .iter()
        .any(|label| label.provider_label_id == system_labels::INBOX)
    {
        return false;
    }

    // if it's not a draft, it's not sent by us, and it has an inbox label, it's a valid inbound message
    if !(msg.is_draft || msg.is_sent) {
        return true;
    }

    // edge case for messages a user send to themselves
    if let Some(from) = &msg.from {
        let sender_email = &from.email;

        let in_to = msg.to.iter().any(|contact| &contact.email == sender_email);

        let in_cc = msg.cc.iter().any(|contact| &contact.email == sender_email);

        let in_bcc = msg.bcc.iter().any(|contact| &contact.email == sender_email);

        if in_to || in_cc || in_bcc {
            return true;
        }
    }
    false
}

/// determine if a message is an outbound message for use in latest_outbound_message_ts
/// - for thread ordering purposes in the FE. (sent view)
pub fn is_outbound(msg: &Message) -> bool {
    // if it has the TRASH label, don't count it as outbound
    if msg
        .labels
        .iter()
        .any(|label| label.provider_label_id == system_labels::TRASH)
    {
        return false;
    }

    msg.is_sent
}

/// determine if a message is a draft created in macro
pub fn is_macro_draft(msg: &Message) -> bool {
    // we don't send drafts to the provider before sending the message, so it won't have a provider id
    msg.is_draft && msg.provider_id.is_none()
}

/// determine if a message is spam/trash for use in latest_non_spam_message_ts
/// - for thread ordering purposes in the FE. (all mail view)
pub fn is_spam_or_trash(msg: &Message) -> bool {
    msg.labels.iter().any(|label| {
        matches!(
            label.provider_label_id.as_str(),
            system_labels::SPAM | system_labels::TRASH
        )
    })
}
/// the message resource returned by the provider layer to the service layer after inserting a
/// message
#[derive(Serialize, Deserialize, Debug, Clone, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SentMessageResource {
    pub db_id: Option<String>,
    pub provider_id: String,
    pub provider_thread_id: String,
    pub thread_db_id: Option<String>,
}

/// Simplified version of message that has no nested fields (contacts, labels, attachments). Direct
/// map from the db::message::Message object, with no body attributes.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimpleMessage {
    pub db_id: Uuid,
    pub provider_id: Option<String>,
    pub thread_db_id: Uuid,
    pub provider_thread_id: Option<String>,
    pub replying_to_id: Option<Uuid>,
    pub global_id: String,
    pub link_id: Uuid,
    pub subject: Option<String>,
    pub snippet: Option<String>,
    pub from_contact_id: Option<Uuid>,
    pub provider_history_id: Option<String>,
    pub internal_date_ts: Option<DateTime<Utc>>,
    pub sent_at: Option<DateTime<Utc>>,
    pub size_estimate: Option<i64>,
    pub is_read: bool,
    pub is_starred: bool,
    pub is_sent: bool,
    pub is_draft: bool,
    pub has_attachments: bool,
    pub headers_json: Option<JsonValue>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

// message format we get from the FE when sending a message
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct MessageToSend {
    pub db_id: Option<Uuid>,
    pub provider_id: Option<String>,
    pub replying_to_id: Option<Uuid>,
    pub provider_thread_id: Option<String>,
    pub thread_db_id: Option<Uuid>,
    pub link_id: Uuid,
    pub subject: String,
    pub to: Option<Vec<ContactInfo>>,
    pub cc: Option<Vec<ContactInfo>>,
    pub bcc: Option<Vec<ContactInfo>>,
    pub body_text: Option<String>,
    pub body_html: Option<String>,
    pub body_macro: Option<String>,
    pub attachments: Option<Vec<AttachmentToSend>>,
    pub headers_json: Option<JsonValue>,
    pub send_time: Option<DateTime<Utc>>,
}

/// Represents a scheduled message that will be sent to the provider at a later time.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScheduledMessage {
    /// the id of the link that the message is associated with.
    pub link_id: Uuid,
    /// the id of the message in our database.
    pub message_id: Uuid,
    /// the time the message is scheduled to be sent.
    pub send_time: DateTime<Utc>,
    /// whether the message has been sent to the provider yet.
    pub sent: bool,
    /// whether the message is currently being processed by the background job.
    pub processing: bool,
    /// The authenticated user who initiated the send, as a principal string
    /// (`macro|…`). `None` for rows created before actor tracking existed.
    pub actor_id: Option<String>,
    /// Code-mode invocation that scheduled this delivery.
    #[serde(default)]
    pub agent_correlation_id: Option<Uuid>,
}

impl From<db::message::ScheduledMessage> for ScheduledMessage {
    fn from(other: db::message::ScheduledMessage) -> Self {
        Self {
            link_id: other.link_id,
            message_id: other.message_id,
            send_time: other.send_time,
            sent: other.sent,
            processing: other.processing,
            actor_id: other.actor_id,
            agent_correlation_id: other.agent_correlation_id,
        }
    }
}

/// Information about an email used in search responses
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ThreadHistoryInfo {
    pub item_id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub viewed_at: Option<DateTime<Utc>>,
    pub snippet: Option<String>,
    pub user_id: String,
    /// The inbox that owns this thread.
    pub link_id: Uuid,
    pub subject: Option<String>,
    /// The sender of the latest email in the thread.
    pub sender: String,
    /// The pretty sender of the latest email in the thread.
    /// This could be the sender's email if there is no contact name for the sender.
    pub pretty_sender: String,
    pub is_read: bool,
    pub inbox_visible: bool,
    /// Whether the thread holds mail the user received, not only mail they
    /// sent or drafted; a thread without any was never in the inbox.
    pub has_received_mail: bool,
    pub is_draft: bool,
    pub is_important: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThreadHistoryRequest {
    pub user_id: String,
    pub thread_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThreadHistoryResponse {
    pub history_map: HashMap<Uuid, ThreadHistoryInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MessageSenderInfo {
    /// The sender of the message.
    pub sender: String,
    /// The pretty sender of the message.
    /// This could be the sender's email if there is no contact name for the sender.
    pub pretty_sender: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MessageSendersRequest {
    pub user_id: String,
    pub message_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MessageSendersResponse {
    pub sender_map: HashMap<Uuid, MessageSenderInfo>,
}

pub trait HasContactInfo {
    fn get_from(&self) -> Option<&ContactInfo>;
    fn get_to(&self) -> &[ContactInfo];
    fn get_cc(&self) -> &[ContactInfo];
    fn get_bcc(&self) -> &[ContactInfo];
}

// Implement the trait for Message
impl HasContactInfo for Message {
    fn get_from(&self) -> Option<&ContactInfo> {
        self.from.as_ref()
    }

    fn get_to(&self) -> &[ContactInfo] {
        &self.to
    }

    fn get_cc(&self) -> &[ContactInfo] {
        &self.cc
    }

    fn get_bcc(&self) -> &[ContactInfo] {
        &self.bcc
    }
}

// Implement the trait for MessageToSend
impl HasContactInfo for MessageToSend {
    fn get_from(&self) -> Option<&ContactInfo> {
        None // MessageToSend doesn't have a from field directly
    }

    fn get_to(&self) -> &[ContactInfo] {
        self.to.as_deref().unwrap_or(&[])
    }

    fn get_cc(&self) -> &[ContactInfo] {
        self.cc.as_deref().unwrap_or(&[])
    }

    fn get_bcc(&self) -> &[ContactInfo] {
        self.bcc.as_deref().unwrap_or(&[])
    }
}

/// The folder to read live from each of a user's mailboxes.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize, AsRefStr)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum RecentMailFolder {
    /// Incoming mail in the inbox.
    #[default]
    Inbox,
    /// Outgoing mail in Sent.
    Sent,
    /// Incoming and outgoing mail, including archived mail, excluding drafts, spam and trash.
    All,
}

/// One recent message read straight from Gmail or Outlook.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecentInboxMessage {
    /// The address of the mailbox the message was read from.
    pub inbox: String,
    pub from: Option<ContactInfo>,
    /// Recipient addresses.
    pub to: Vec<String>,
    /// Copied addresses.
    pub cc: Vec<String>,
    /// At most 200 characters.
    pub subject: Option<String>,
    /// A preview of the body: the provider's, at most 300 characters by
    /// default, or up to 500 from the body when a caller asks for more.
    pub snippet: Option<String>,
    pub received_at: Option<DateTime<Utc>>,
    /// The provider's thread ID (Gmail threadId or Outlook conversationId).
    pub thread_id: Option<String>,
    /// The Macro thread ID when the provider thread has been synced.
    pub macro_thread_id: Option<Uuid>,
    /// `INBOX` for inbox membership, `UNREAD` for unread mail and `SENT` for
    /// mail sent by the mailbox owner. Includes user labels or categories by
    /// display name. Gmail also includes other system label IDs and uses IDs
    /// for labels whose names could not be resolved.
    #[serde(default)]
    pub labels: Vec<String>,
    /// The body as plain text, for a longer preview; never sent.
    #[serde(skip)]
    pub body: Option<String>,
}

/// The newest messages across a user's own inboxes, newest first.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RecentInboxMessagesResponse {
    pub messages: Vec<RecentInboxMessage>,
    /// Mailboxes omitted from this read; messages from healthy mailboxes remain.
    #[serde(default)]
    pub unreadable_mailboxes: Vec<UnreadableMailbox>,
}

/// An owned mailbox whose requested recent-mail context could not be read.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UnreadableMailbox {
    pub link_id: Uuid,
    pub reason: UnreadableMailboxReason,
}

/// Why recent-mail context is partial, without provider prose or credentials.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum UnreadableMailboxReason {
    /// This provider cannot fulfill the requested folder, date or size window.
    Unsupported,
    /// The provider read failed; other mailboxes may still be available.
    ProviderError,
}
