//! What the inbox reads return beyond a bare [`Link`].

use email_types::service::{self, link::Link};
use uuid::Uuid;

/// An inbox email search can reach, and whether its disconnect has started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchInbox {
    /// The link id.
    pub id: Uuid,
    /// `deleting_at` is set: the mailbox is being disconnected and its rows
    /// purged, and its documents stay in the search index until that ends.
    pub deleting: bool,
}

/// An accessible inbox plus the per-inbox details the links list endpoint
/// renders: settings, latest backfill job status, and the self-contact photo.
#[derive(Debug, Clone)]
pub struct InboxDetails {
    /// What keeps an IMAP inbox from syncing, if anything.
    pub mailbox_issue: Option<service::link::MailboxIssue>,
    /// Messages the IMAP engine could not read; retried by its full scans.
    pub unreadable_messages: u32,
    /// Raw saved From name of an IMAP inbox; the email domain validates it.
    pub sender_name: Option<String>,
    /// The inbox's link.
    pub link: Link,
    /// The inbox's settings, or their defaults when it has no settings row.
    pub settings: service::settings::Settings,
    /// The status of the inbox's newest backfill job.
    pub latest_backfill_status: Option<service::backfill::BackfillJobStatus>,
    /// The self-contact's photo.
    pub photo_url: Option<String>,
    /// The provider OAuth scopes recorded for the link's grant. An empty vector
    /// represents either an absent grant-state row or the initial version-0 state.
    pub provider_granted_scopes: Vec<String>,
    /// Whether the user turned the calendar capability off for this inbox.
    /// Distinguishes a deliberate opt-out from a grant that never carried the
    /// calendar scopes, which read identically from the scopes alone.
    pub calendar_disabled: bool,
    /// Whether the inbox has a calendar account in Macro, i.e. whether there
    /// is calendar data to remove. Independent of the recorded scopes, which
    /// stop satisfying the capability check whenever Macro changes the scope
    /// set it requests.
    pub has_calendar_data: bool,
    /// Whether folder discovery found that the provider serves no mailbox
    /// for the account (Outlook only), so sync is waiting for one.
    pub mailbox_unavailable: bool,
    /// Whether the inbox was disconnected and its background deletion has not
    /// finished yet.
    pub removing: bool,
    /// Whether the inbox's owner is a promoted shared mailbox.
    pub promoted_shared: bool,
    /// Whether anyone besides the reader holds a delegation edge to the inbox.
    pub delegated_to_others: bool,
}

/// One of a user's own inboxes, with the credential generations a provider
/// read is bound to.
#[derive(Debug, Clone)]
pub struct ReadableInbox {
    /// The link id.
    pub id: Uuid,
    /// The inbox address.
    pub email_address: String,
    /// Gmail or Outlook.
    pub provider: service::link::UserProvider,
    /// The link's sync generation.
    pub sync_generation: i64,
    /// The link's grant generation.
    pub grant_generation: i64,
}
