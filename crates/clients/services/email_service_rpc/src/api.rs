//! The internal API's own types: what callers send and get back. Mail is
//! untrusted content and user ids carry email addresses, so none of these is
//! ever logged.
//!
//! The agent mailbox and `mail` admin types mirror `agent_mailbox_core`'s,
//! which this crate (a client) may not depend on: email_service converts its
//! domain values to them, and each caller to its own.

use chrono::{DateTime, Utc};
use uuid::Uuid;

pub use email_types::email::service::address::ContactInfo;
pub use email_types::email::service::message::{
    RecentInboxMessage, RecentInboxMessagesResponse, RecentMailFolder, UnreadableMailbox,
    UnreadableMailboxReason,
};
pub use macro_user_id::user_id::MacroUserIdStr;

/// Which recent mail to read across a user's own mailboxes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecentRead {
    /// Up to `limit` (1 to 100) of the newest inbox messages, with the
    /// provider's snippets, or snippets of up to `snippet_chars` (at most
    /// 500) filled from the body where the provider's is shorter.
    Newest {
        /// How many.
        limit: u16,
        /// The snippets' length, when not the provider's.
        snippet_chars: Option<u16>,
    },
    /// The last days of one folder.
    Window(InboxWindow),
}

/// A read of the last days of a user's mail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InboxWindow {
    /// Folder to read across the user's mailboxes.
    pub folder: RecentMailFolder,
    /// 1 to 30.
    pub days: u16,
    /// 1 to 500.
    pub limit: u16,
    /// How many of the newest carry a snippet.
    pub texts: u16,
    /// 1 to 500.
    pub snippet_chars: u16,
}

/// An agent's mailbox as its team admins see it. Reading never makes one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExistingMailbox {
    /// Its address; none while the agent has no mailbox.
    pub address: Option<String>,
    /// `"fake vendor, not live"` when a fake provider serves the mailbox.
    pub notice: Option<String>,
    /// Where making it stands.
    pub setup: MailboxSetup,
}

/// Where making an agent's mailbox stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MailboxSetup {
    /// It exists.
    Ready {
        /// Its address.
        address: String,
    },
    /// Being made; no attempt has failed yet.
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

/// Why making an agent's mailbox failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::EnumIter)]
pub enum ProvisionFailure {
    /// The provider account's mailbox cap is full.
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

/// Which page of an agent's messages to list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MessagePage {
    /// The previous page's `next_cursor`.
    pub cursor: Option<String>,
    /// 1 to 50; 20 when absent.
    pub limit: Option<u8>,
}

/// Received or sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::EnumIter)]
pub enum MessageDirection {
    /// Received by the mailbox.
    Inbound,
    /// Sent from it.
    Outbound,
}

/// The provider's prompt-injection verdict. Advisory: a message rated
/// `None` is still untrusted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::EnumIter)]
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

/// One message as the provider returned it, without its HTML.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailMessage {
    /// The provider's id.
    pub id: String,
    /// Its conversation.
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
    /// The provider's verdict.
    pub injection_risk: InjectionRisk,
}

/// One page of an agent's messages, newest first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageList {
    /// The messages.
    pub messages: Vec<MailMessage>,
    /// The next page's cursor.
    pub next_cursor: Option<String>,
}

/// One message as the agent's team admins read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverseenMessage {
    /// The message.
    pub message: MailMessage,
    /// Its HTML body, sanitized.
    pub html_body: Option<String>,
    /// [`Self::html_body`] with the quoted thread cut off.
    pub replyless_html_body: Option<String>,
}

/// Where a page of the mailbox index starts: after this message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexCursor {
    /// The last listed message's time.
    pub at: DateTime<Utc>,
    /// The last listed message.
    pub message_id: String,
}

/// An outbound message's send state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::EnumIter)]
pub enum SendState {
    /// Past a send cap; goes out at its `send_at`.
    Queued,
    /// Being sent now.
    Sending,
    /// The provider accepted it.
    Sent,
    /// The provider refused it for good.
    Failed,
}

/// One message of the mailbox index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexedMessage {
    /// The provider's id.
    pub message_id: String,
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
    /// The body's first line.
    pub preview: String,
    /// The plain-text body; left out of lists.
    pub text_body: Option<String>,
    /// When it was received or sent.
    pub at: DateTime<Utc>,
    /// The provider's verdict.
    pub injection_risk: InjectionRisk,
    /// Outbound mail only.
    pub send_state: Option<SendState>,
    /// A queued send's due time.
    pub send_at: Option<DateTime<Utc>>,
}

/// A page of the mailbox index, newest first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexPage {
    /// The messages, without bodies.
    pub messages: Vec<IndexedMessage>,
    /// Where the next page starts; none on the last page.
    pub next: Option<IndexCursor>,
}

/// One operator `mail` command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MailCommand {
    /// Every mailbox the provider account holds.
    List,
    /// Delete a removed agent's mailbox. Refused for an agent still seated.
    Release {
        /// The agent.
        agent: MacroUserIdStr<'static>,
        /// The agent's user id as the operator typed it.
        confirm: MacroUserIdStr<'static>,
    },
    /// Delete a mailbox this environment made that none of its agents
    /// holds.
    DeleteOrphan {
        /// The provider's mailbox id.
        mailbox: String,
        /// The mailbox id as the operator typed it.
        confirm: String,
    },
}

/// What a [`MailCommand`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MailOutcome {
    /// Every mailbox the provider account holds.
    Mailboxes {
        /// The environment that placed them.
        environment: String,
        /// The mailboxes.
        mailboxes: Vec<MailboxView>,
    },
    /// This environment records no mailbox for the agent.
    NothingToRelease,
    /// The agent's mailbox and its mail are deleted.
    Released {
        /// The provider's mailbox id.
        mailbox: String,
    },
    /// The orphan and its mail are deleted.
    Deleted {
        /// The provider's mailbox id.
        mailbox: String,
    },
}

/// One provider mailbox as an operator sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailboxView {
    /// The provider's mailbox id.
    pub id: String,
    /// Whose it is.
    pub ownership: MailboxOwnership,
    /// When the provider made it, when it says.
    pub created_at: Option<DateTime<Utc>>,
    /// How many messages it holds, when the provider says.
    pub message_count: Option<u64>,
    /// When its newest message arrived or went out.
    pub newest_mail: NewestMail,
}

/// Whose a provider mailbox is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MailboxOwnership {
    /// This environment records it, for this agent.
    ThisEnvironment {
        /// The agent.
        agent: MacroUserIdStr<'static>,
    },
    /// Another environment made it.
    OtherEnvironment {
        /// That environment.
        environment: String,
    },
    /// Made here a while ago and recorded nowhere: safe to delete.
    Orphan,
    /// Made here moments ago, not recorded yet.
    Recording,
    /// Made before mailboxes were tagged, not in this database.
    Untagged,
}

/// A mailbox's newest message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NewestMail {
    /// It holds none.
    None,
    /// It arrived or went out then.
    At(DateTime<Utc>),
    /// Reading it failed.
    Unknown,
}

/// What a draft ahead of time came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DraftAheadOutcome {
    /// A new draft was saved.
    Created {
        /// The draft.
        draft_id: Uuid,
    },
    /// The message already had a reply draft, or another request is writing
    /// one.
    Existing {
        /// The draft, once there is one.
        draft_id: Option<Uuid>,
    },
    /// Nothing was written.
    Skipped(DraftSkipReason),
}

/// Why a draft ahead of time wasn't written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::EnumIter, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum DraftSkipReason {
    /// The owner didn't turn drafts ahead of time on.
    AheadOff,
    /// The day's drafts ahead of time were written.
    DailyCap,
    /// The thread has an unsent draft.
    ThreadHasDraft,
}
