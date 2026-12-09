//! Email drafts and send outcomes, in the wire shape of the SendEmail tool's
//! arguments and response, which runs them. Keep the two in step: a review
//! persists these and the tool decodes them.
use email_validator::EmailAddress;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// A recipient for an email.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct EmailRecipient {
    /// The recipient's email address.
    pub email: EmailAddress,
    /// The recipient's display name (optional).
    #[serde(default)]
    pub name: Option<String>,
}

/// A Macro document attached to an outgoing email as a file.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct EmailAttachment {
    /// The id of the Macro document to attach. It must be a stored file -
    /// an uploaded PDF, image, spreadsheet, Word document, or other upload -
    /// that the user can view. A Macro-native document (one written in the
    /// editor) has no file to attach; link to it in the body instead.
    pub document_id: Uuid,
}

/// Compose and send an email. Creates a draft and immediately queues it for delivery.
#[derive(Debug, Serialize, Deserialize, JsonSchema, specta::Type, Clone)]
#[schemars(
    title = "SendEmail",
    description = "Draft, compose, and send an email the user confirms in a review card or composer. Use this tool whenever the user asks you to draft, write, compose, or send an email (or reply to one) from the agent session view or from chat — never write the email as plain text there. It opens the draft for the user to review, edit, and confirm before it is sent, so it is the correct tool even when the user only wants a draft. Do NOT use it for a prompt that came from a channel or document thread — the context block names a conversation parent when it did, and there is no surface to review a draft in: write the email out in your reply, ask whether to send it, and use SendConfirmedEmail once the user approves. To reply to an existing message, provide the replying_to_id; the reply then goes out from the inbox that received it unless `from` says otherwise. To attach files, list the Macro documents in attachments — uploaded files such as PDFs, images, spreadsheets, or Word documents the user can view; the user can add or remove attachments in the composer before sending. Write the body in Markdown — use **bold**, *italics*, lists, links, and other standard Markdown formatting. The draft composer renders the Markdown for the user to review and edit; the composer produces HTML that is sent as the actual email body."
)]
#[serde(rename_all = "camelCase")]
pub struct SendEmail {
    /// The subject line of the email.
    pub subject: String,
    /// The address to send from, when the user has more than one and this
    /// email belongs to a particular one: the exact `emailAddress` of a
    /// connected inbox (`ListInboxes` lists them, and `GetThread` reports the
    /// `inbox` a thread belongs to), or a verified Gmail send-as alias of one,
    /// which then sends from that inbox under the alias's display name. Omit
    /// it unless you know which address is right: a reply then goes out from
    /// the inbox that received the message it answers, and a new email from
    /// the user's primary inbox. The user can change it in the composer
    /// either way.
    #[serde(default)]
    pub from: Option<String>,
    /// The body of the email, written as Markdown. A host with a composer
    /// (chat) replaces this with the base64url-encoded HTML the composer
    /// exported before the tool runs; a host without one (an agent session)
    /// leaves the Markdown, and this tool renders it the same way.
    pub body: String,
    /// The primary recipients (To field).
    pub to: Vec<EmailRecipient>,
    /// Carbon copy recipients (optional).
    #[serde(default)]
    pub cc: Vec<EmailRecipient>,
    /// Blind carbon copy recipients (optional).
    #[serde(default)]
    pub bcc: Vec<EmailRecipient>,
    /// The ID of a message to reply to (optional). When set, the email is
    /// sent as a reply within the same thread.
    #[serde(default)]
    pub replying_to_id: Option<Uuid>,
    /// Per-message signature override, set by the composer's signature preview —
    /// not normally by you. Omit to use the inbox's default policy (always on a
    /// new email; on replies/forwards only when the user enabled it). `false`
    /// excludes the signature for this one email.
    #[serde(default)]
    pub include_signature: Option<bool>,
    /// Macro documents to attach as files (optional). Each must be an
    /// uploaded file the user can view; together they may total 18 MB.
    #[serde(default)]
    pub attachments: Vec<EmailAttachment>,
}

/// Response from the SendEmail tool.
#[expect(
    missing_docs,
    reason = "docs are part of the generated review types and JSON schema, which match the tool's undocumented response"
)]
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum SendEmailResponse {
    Sent {
        /// The database ID of the sent message.
        message_id: Uuid,
        /// The thread ID the message belongs to.
        thread_id: Uuid,
    },
    ConvertedToDraft {
        draft_id: Uuid,
    },
    UserEdited,
}
