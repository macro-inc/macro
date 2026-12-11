use crate::api::settings::Settings;
use chrono::{DateTime, Utc};
use macro_user_id::{email::EmailStr, user_id::MacroUserIdStr};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

/// Coarse sync state for an inbox, used to render a one-line hint in the
/// multi-inbox settings list. Derived from the link's `is_sync_active` flag, its
/// reauth health, whether the provider serves its mailbox, and its most recent
/// backfill job.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, ToSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SyncStatus {
    /// A backfill is queued or running.
    Syncing,
    /// The inbox finished backfilling and is actively syncing.
    UpToDate,
    /// The most recent backfill failed; the user can re-sync to recover.
    Error,
    /// The link's Google grant has stopped working; the user must reconnect.
    NeedsReauth,
    /// Microsoft serves no mailbox for this Outlook account (no Exchange
    /// Online licence, or an inactive mailbox); sync resumes once it has one.
    MailboxUnavailable,
    /// Syncing has been turned off for this inbox.
    Inactive,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, ToSchema)]
#[serde(rename_all = "UPPERCASE")]
pub enum UserProvider {
    Gmail,
    /// Microsoft Outlook and Microsoft 365.
    Outlook,
    /// An inbox connected through IMAP and SMTP.
    Imap,
}

impl UserProvider {
    pub fn as_str(&self) -> &'static str {
        match self {
            UserProvider::Gmail => "GMAIL",
            UserProvider::Outlook => "OUTLOOK",
            UserProvider::Imap => "IMAP",
        }
    }
}

impl std::fmt::Display for UserProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl From<crate::email::service::link::UserProvider> for UserProvider {
    fn from(provider: crate::email::service::link::UserProvider) -> Self {
        match provider {
            crate::email::service::link::UserProvider::Gmail => UserProvider::Gmail,
            crate::email::service::link::UserProvider::Outlook => UserProvider::Outlook,
            crate::email::service::link::UserProvider::Imap => UserProvider::Imap,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Link {
    pub id: Uuid,
    #[schema(value_type = String)]
    pub macro_id: MacroUserIdStr<'static>,
    pub fusionauth_user_id: String,
    #[schema(value_type = String)]
    pub email_address: EmailStr<'static>,
    /// The inbox's own profile photo (its self-contact's SFS photo), if synced.
    pub photo_url: Option<String>,
    pub provider: UserProvider,
    pub is_sync_active: bool,
    /// Reports `INACTIVE` while the inbox is being removed: clients released
    /// before `removing` existed only know these values.
    pub sync_status: SyncStatus,
    /// Whether the inbox was disconnected and its data is still being deleted
    /// in the background. It leaves the list once that finishes.
    pub removing: bool,
    /// Sync issue independent of rejected credentials.
    #[serde(default)]
    pub mailbox_issue: Option<crate::service::link::MailboxIssue>,
    /// Messages whose headers could not be read; full scans retry them.
    #[serde(default)]
    pub unreadable_messages: u32,
    /// Whether the link's Google grant needs to be reconnected. Drives the
    /// per-inbox reconnect prompt independently of the sync-status badge.
    pub needs_reauth: bool,
    /// Whether the link's Google grant is missing the calendar scope. True for
    /// inboxes connected before the calendar capability existed (and for
    /// grants where the user declined it); drives the per-inbox calendar
    /// upgrade prompt. Re-running the connect flow records the new grant.
    pub needs_calendar_permission: bool,
    /// Whether the user turned calendar off for this inbox, which also removed
    /// its calendar data. `needs_calendar_permission` is true either way, so
    /// this is what separates "never granted" from "deliberately off" —
    /// unprompted calendar nags must stay quiet for the latter.
    pub calendar_disabled: bool,
    /// Whether Macro holds calendar data for this inbox. Drives the turn-off
    /// control on its own, so removing that data never depends on the recorded
    /// scopes still matching the set Macro requests today — a set that changes
    /// as the integration narrows, stranding data behind a capability check
    /// that no longer recognizes an older grant.
    pub has_calendar_data: bool,
    pub settings: Settings,
    pub is_primary: bool,
    /// Whether the caller owns this inbox. False for an inbox another account
    /// owns that the caller reaches through a delegation edge, the caller's
    /// own other Macro account's included.
    pub is_own: bool,
    /// Whether removing this inbox disconnects it for everyone and deletes its
    /// data, rather than only removing the caller's access: true for the
    /// caller's own inbox and for a shared inbox no one else can still open.
    #[serde(default)]
    pub removal_disconnects: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}
