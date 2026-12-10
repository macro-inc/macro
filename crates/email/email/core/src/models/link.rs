use chrono::{DateTime, Utc};
use macro_user_id::{email::EmailStr, user_id::MacroUserIdStr};
use uuid::Uuid;

#[cfg(test)]
mod test;

/// Whether `caller` owns an inbox whose owner is `owner`. Any other inbox a
/// caller reaches is another account's, through a delegation edge.
pub fn is_own_inbox(owner: &MacroUserIdStr<'_>, caller: &str) -> bool {
    owner.as_ref() == caller
}

/// Whether this email link needs a provider calendar grant.
pub fn calendar_permission_required(
    provider: email_types::service::link::UserProvider,
    granted_scopes: &[String],
    disabled: bool,
) -> bool {
    use email_types::service::link::UserProvider;

    match provider {
        UserProvider::Gmail => {
            disabled
                || !calendar_events_core::models::GoogleScopeSet::from_scopes(
                    granted_scopes.iter().cloned(),
                )
                .has_calendar_capability()
        }
        UserProvider::Outlook => {
            disabled
                || !granted_scopes.iter().any(|scope| {
                    scope
                        .rsplit('/')
                        .next()
                        .is_some_and(|scope| scope.eq_ignore_ascii_case("Calendars.ReadWrite"))
                })
        }
        UserProvider::Imap => false,
    }
}

/// The provider of this email
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, strum::EnumString,
)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
pub enum UserProvider {
    Gmail,
    /// Microsoft Outlook and Microsoft 365.
    Outlook,
    /// An inbox connected through IMAP and SMTP.
    Imap,
}

impl UserProvider {
    /// Maximum combined attachment bytes admitted when editing or moving drafts.
    pub const fn max_message_bytes(self) -> u32 {
        match self {
            Self::Gmail => 18_000_000,
            Self::Outlook => 150_000_000,
            Self::Imap => 25_000_000,
        }
    }

    /// Whether this provider uses durable folder streams, drafts and commands.
    pub fn uses_mailbox_framework(self) -> bool {
        match self {
            Self::Gmail => false,
            Self::Outlook | Self::Imap => true,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            UserProvider::Gmail => "GMAIL",
            UserProvider::Outlook => "OUTLOOK",
            UserProvider::Imap => "IMAP",
        }
    }
}

/// Status of the latest initial mailbox backfill, when one exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmailBackfillStatus {
    /// The backfill is queued but has not started.
    Init,
    /// The backfill is currently running.
    InProgress,
    /// The backfill completed successfully.
    Complete,
    /// The backfill was cancelled.
    Cancelled,
    /// The backfill failed.
    Failed,
}

/// Coarse user-facing synchronization state for an accessible inbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmailSyncStatus {
    /// Initial mailbox synchronization is queued or running.
    Syncing,
    /// The inbox is active and its latest backfill is complete.
    UpToDate,
    /// The latest initial mailbox synchronization failed.
    Error,
    /// The provider grant must be reauthorized before synchronization can resume.
    NeedsReauth,
    /// The provider serves no mailbox for the account (an Outlook account
    /// without an Exchange Online mailbox); synchronization waits for one.
    MailboxUnavailable,
    /// Synchronization is disabled for the inbox.
    Inactive,
    /// The inbox is disconnected and its data is being deleted in the
    /// background; it disappears once that finishes.
    Removing,
}

impl EmailSyncStatus {
    /// Derive the user-facing state from persisted synchronization facts.
    pub fn derive(
        removing: bool,
        is_sync_active: bool,
        needs_reauth: bool,
        mailbox_unavailable: bool,
        latest_backfill_status: Option<EmailBackfillStatus>,
    ) -> Self {
        if removing {
            return Self::Removing;
        }

        if !is_sync_active {
            return Self::Inactive;
        }

        if needs_reauth {
            return Self::NeedsReauth;
        }

        if mailbox_unavailable {
            return Self::MailboxUnavailable;
        }

        match latest_backfill_status {
            Some(EmailBackfillStatus::Init | EmailBackfillStatus::InProgress) => Self::Syncing,
            Some(EmailBackfillStatus::Failed | EmailBackfillStatus::Cancelled) => Self::Error,
            Some(EmailBackfillStatus::Complete) | None => Self::UpToDate,
        }
    }
}

/// Signature settings associated with an accessible inbox.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UserEmailLinkSettings {
    /// Whether signatures are included on replies and forwards.
    pub signature_on_replies_forwards: bool,
    /// Saved, sanitized signature HTML, when configured.
    pub signature: Option<String>,
    /// The inbox's send-as aliases that have their own signature, by address.
    /// An alias left out sends `signature`.
    pub alias_signatures: Vec<UserEmailAliasSignature>,
}

/// The saved signature of one send-as alias of an inbox.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserEmailAliasSignature {
    /// The alias's address, in lower case.
    pub email_address: String,
    /// Saved, sanitized signature HTML.
    pub signature: String,
}

/// Persisted facts required to build an enriched user-scoped email link.
///
/// This is returned by the repository port. The domain service derives
/// [`EmailSyncStatus`] from these facts before returning a [`UserEmailLink`].
#[derive(Debug, Clone)]
pub struct EmailInboxDetails {
    /// Stable email link identifier.
    pub id: Uuid,
    /// Macro user that owns the inbox.
    pub macro_id: MacroUserIdStr<'static>,
    /// Provider email address for the inbox.
    pub email_address: EmailStr<'static>,
    /// SFS URL of the inbox's self-contact photo, when available.
    pub photo_url: Option<String>,
    /// Email provider.
    pub provider: UserProvider,
    /// Whether ongoing provider synchronization is enabled.
    pub is_sync_active: bool,
    /// Whether the inbox was disconnected and its background deletion has not
    /// finished yet.
    pub removing: bool,
    /// Whether the provider grant must be reauthorized.
    pub needs_reauth: bool,
    /// Whether the provider serves no mailbox for the account.
    pub mailbox_unavailable: bool,
    /// Inbox signature settings.
    pub settings: UserEmailLinkSettings,
    /// Name in the From header of the inbox's own outgoing mail (IMAP only).
    pub sender_name: Option<super::SenderDisplayName>,
    /// Whether this is the owner's primary inbox.
    pub is_primary: bool,
    /// Latest initial backfill status, when one exists.
    pub latest_backfill_status: Option<EmailBackfillStatus>,
    /// Whether the recorded Google grant lacks the calendar capability.
    pub needs_calendar_permission: bool,
    /// Whether the owner turned the inbox's calendar off.
    pub calendar_disabled: bool,
    /// Whether a calendar account has been provisioned for the inbox.
    pub has_calendar_data: bool,
    /// Link creation timestamp.
    pub created_at: DateTime<Utc>,
    /// Link last-updated timestamp.
    pub updated_at: DateTime<Utc>,
}

/// Enriched email link visible to an authenticated user.
///
/// The model intentionally omits the provider's authentication-system user ID,
/// which is an internal credential-linking detail rather than user-facing data.
#[derive(Debug, Clone)]
pub struct UserEmailLink {
    /// Importance of a locally composed draft from this account's own address.
    pub draft_is_signal: bool,
    /// Stable email link identifier.
    pub id: Uuid,
    /// Macro user that owns the inbox.
    pub macro_id: MacroUserIdStr<'static>,
    /// Provider email address for the inbox.
    pub email_address: EmailStr<'static>,
    /// SFS URL of the inbox's self-contact photo, when available.
    pub photo_url: Option<String>,
    /// Email provider.
    pub provider: UserProvider,
    /// Whether ongoing provider synchronization is enabled.
    pub is_sync_active: bool,
    /// Coarse synchronization state derived by the email domain.
    pub sync_status: EmailSyncStatus,
    /// Whether the provider grant must be reauthorized.
    pub needs_reauth: bool,
    /// Inbox signature settings.
    pub settings: UserEmailLinkSettings,
    /// Name in the From header of the inbox's own outgoing mail (IMAP only).
    pub sender_name: Option<super::SenderDisplayName>,
    /// Whether this is the owner's primary inbox.
    pub is_primary: bool,
    /// Whether the recorded Google grant lacks the calendar capability.
    pub needs_calendar_permission: bool,
    /// Whether the owner turned the inbox's calendar off.
    pub calendar_disabled: bool,
    /// Whether a calendar account has been provisioned for the inbox.
    pub has_calendar_data: bool,
    /// Link creation timestamp.
    pub created_at: DateTime<Utc>,
    /// Link last-updated timestamp.
    pub updated_at: DateTime<Utc>,
}

impl UserEmailLink {
    /// `draft_is_signal` comes from the inbox's sender overrides, which the
    /// details row does not carry.
    pub fn from_details(details: EmailInboxDetails, draft_is_signal: bool) -> Self {
        Self {
            draft_is_signal,
            id: details.id,
            macro_id: details.macro_id,
            email_address: details.email_address,
            photo_url: details.photo_url,
            provider: details.provider,
            is_sync_active: details.is_sync_active,
            sync_status: EmailSyncStatus::derive(
                details.removing,
                details.is_sync_active,
                details.needs_reauth,
                details.mailbox_unavailable,
                details.latest_backfill_status,
            ),
            needs_reauth: details.needs_reauth,
            settings: details.settings,
            sender_name: details.sender_name,
            is_primary: details.is_primary,
            needs_calendar_permission: details.needs_calendar_permission,
            calendar_disabled: details.calendar_disabled,
            has_calendar_data: details.has_calendar_data,
            created_at: details.created_at,
            updated_at: details.updated_at,
        }
    }
}

#[derive(Clone)]
pub struct Link {
    pub id: Uuid,
    pub macro_id: MacroUserIdStr<'static>,
    pub fusionauth_user_id: String,
    pub email_address: EmailStr<'static>,
    pub provider: UserProvider,
    pub is_sync_active: bool,
    pub is_primary: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// What a composed email knows about where it should be sent from.
///
/// Both fields come from the caller and name an inbox by value, so neither is
/// trusted: resolution only ever settles on an inbox the caller can reach.
#[derive(Debug, Clone, Copy, Default)]
pub struct SendingInboxRequest<'a> {
    /// The inbox address the caller chose, when they chose one.
    pub requested_address: Option<&'a str>,
    /// The message this email replies to, when it is a reply.
    pub replying_to_id: Option<Uuid>,
}

/// The inbox a composed email is sent from, with the set it came out of.
#[derive(Clone)]
pub struct ResolvedSendingInbox {
    /// The sending inbox.
    pub link: Link,
    /// The verified send-as alias of `link` the caller asked to send from.
    /// `None` sends from the inbox's own address.
    pub sender_address: Option<EmailStr<'static>>,
    /// Every inbox the caller can reach. A reply target may live in any of
    /// them, so a send has to be given the whole set rather than just `link`.
    pub accessible_inboxes: Vec<Link>,
}
