use std::sync::Arc;

use async_graphql::{ComplexObject, Enum, ErrorExtensions, ID, SimpleObject};
use email_core::models::{
    EmailRecipientScore, EmailSyncStatus, LabelListVisibility, LabelType, LinkLabel,
    MessageListVisibility, SenderDisplayName, UserEmailAliasSignature, UserEmailLink,
    UserEmailLinkSettings, UserProvider,
};
use email_core::ports::EmailUserService;
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

mod senders;

/// Canonical normalized GraphQL email label used by both email threads and
/// the authenticated user's label catalog.
#[derive(SimpleObject)]
#[graphql(name = "GraphqlSoupEmailLabel")]
pub struct GraphqlEmailLabel {
    /// Stable database identifier for the label.
    id: ID,
    /// Identifier of the email link that owns the label.
    link_id: ID,
    /// Provider-specific label identifier.
    provider_label_id: String,
    /// User-visible label name.
    name: String,
    /// Label creation timestamp in RFC 3339 format.
    created_at: String,
    /// Provider message-list visibility value.
    message_list_visibility: &'static str,
    /// Provider label-list visibility value.
    label_list_visibility: &'static str,
    /// Whether the label is provider-created or user-created.
    #[graphql(name = "type")]
    type_: &'static str,
}

impl GraphqlEmailLabel {
    /// Construct the canonical label object from domain label fields.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: Uuid,
        link_id: Uuid,
        provider_label_id: String,
        name: String,
        created_at: chrono::DateTime<chrono::Utc>,
        message_list_visibility: MessageListVisibility,
        label_list_visibility: LabelListVisibility,
        type_: LabelType,
    ) -> Self {
        Self {
            id: ID(id.to_string()),
            link_id: ID(link_id.to_string()),
            provider_label_id,
            name,
            created_at: created_at.to_rfc3339(),
            message_list_visibility: match message_list_visibility {
                MessageListVisibility::Show => "show",
                MessageListVisibility::Hide => "hide",
            },
            label_list_visibility: match label_list_visibility {
                LabelListVisibility::LabelShow => "label_show",
                LabelListVisibility::LabelShowIfUnread => "label_show_if_unread",
                LabelListVisibility::LabelHide => "label_hide",
            },
            type_: match type_ {
                LabelType::System => "system",
                LabelType::User => "user",
            },
        }
    }
}

impl From<LinkLabel> for GraphqlEmailLabel {
    fn from(label: LinkLabel) -> Self {
        Self::new(
            label.id,
            label.link_id,
            label.provider_label_id,
            label.name,
            label.created_at,
            label.message_list_visibility,
            label.label_list_visibility,
            label.type_,
        )
    }
}

/// Email provider for an authenticated user's linked inbox.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphqlEmailProvider {
    /// Google Gmail.
    Gmail,
    /// Microsoft Outlook and Microsoft 365.
    Outlook,
    /// A mailbox connected over IMAP and SMTP.
    Imap,
}

impl From<UserProvider> for GraphqlEmailProvider {
    fn from(provider: UserProvider) -> Self {
        match provider {
            UserProvider::Gmail => Self::Gmail,
            UserProvider::Outlook => Self::Outlook,
            UserProvider::Imap => Self::Imap,
        }
    }
}

/// Coarse synchronization state for an authenticated user's linked inbox.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphqlEmailSyncStatus {
    /// Initial synchronization is queued or running.
    Syncing,
    /// The inbox is active and synchronized.
    UpToDate,
    /// Initial synchronization failed or was cancelled.
    Error,
    /// The provider grant must be reauthorized.
    NeedsReauth,
    /// The provider serves no mailbox for the account.
    MailboxUnavailable,
    /// Synchronization is disabled.
    Inactive,
    /// The inbox was disconnected and its data is being deleted in the
    /// background; it leaves the list once that finishes.
    Removing,
}

impl From<EmailSyncStatus> for GraphqlEmailSyncStatus {
    fn from(status: EmailSyncStatus) -> Self {
        match status {
            EmailSyncStatus::Syncing => Self::Syncing,
            EmailSyncStatus::UpToDate => Self::UpToDate,
            EmailSyncStatus::Error => Self::Error,
            EmailSyncStatus::NeedsReauth => Self::NeedsReauth,
            EmailSyncStatus::MailboxUnavailable => Self::MailboxUnavailable,
            EmailSyncStatus::Inactive => Self::Inactive,
            EmailSyncStatus::Removing => Self::Removing,
        }
    }
}

/// Signature settings embedded in an authenticated user's email link.
#[derive(SimpleObject)]
pub struct GraphqlEmailLinkSettings {
    /// Whether signatures are included on replies and forwards.
    signature_on_replies_forwards: bool,
    /// Saved, sanitized signature HTML, when configured.
    signature: Option<String>,
}

/// The saved signature of one send-as alias of an email link.
#[derive(SimpleObject)]
pub struct GraphqlEmailAliasSignature {
    /// The alias's address, in lower case.
    email_address: String,
    /// Saved, sanitized signature HTML.
    signature: String,
}

impl From<UserEmailLinkSettings> for GraphqlEmailLinkSettings {
    fn from(settings: UserEmailLinkSettings) -> Self {
        Self {
            signature_on_replies_forwards: settings.signature_on_replies_forwards,
            signature: settings.signature,
        }
    }
}

impl From<UserEmailAliasSignature> for GraphqlEmailAliasSignature {
    fn from(alias: UserEmailAliasSignature) -> Self {
        Self {
            email_address: alias.email_address,
            signature: alias.signature,
        }
    }
}

/// Enriched email link accessible to the authenticated user.
#[derive(SimpleObject)]
#[graphql(name = "GraphqlEmailLink", complex)]
pub struct GraphqlEmailLink<S: EmailUserService> {
    #[graphql(skip)]
    service: Arc<S>,
    #[graphql(skip)]
    viewer: MacroUserIdStr<'static>,
    #[graphql(skip)]
    link_id: Uuid,
    /// Whether drafts from this account's own sender are classified as Signal.
    draft_is_signal: bool,
    /// Stable email link identifier.
    id: ID,
    /// Macro user that owns the inbox.
    macro_id: String,
    /// Provider email address for the inbox.
    email_address: String,
    /// SFS URL of the inbox's self-contact photo, when available.
    photo_url: Option<String>,
    /// Email provider.
    provider: GraphqlEmailProvider,
    /// Whether ongoing provider synchronization is enabled.
    is_sync_active: bool,
    /// Coarse synchronization state derived by the email domain.
    sync_status: GraphqlEmailSyncStatus,
    /// Whether the provider grant must be reauthorized.
    needs_reauth: bool,
    /// Inbox signature settings.
    settings: GraphqlEmailLinkSettings,
    /// Send-as aliases with their own signature; any other alias sends
    /// `settings.signature`.
    alias_signatures: Vec<GraphqlEmailAliasSignature>,
    /// Name in the From header of this inbox's own outgoing mail, when its
    /// owner saved one. Only IMAP inboxes have one.
    sender_name: Option<String>,
    /// Whether this is the owner's primary inbox.
    is_primary: bool,
    /// Whether the recorded Google grant lacks the calendar capability.
    needs_calendar_permission: bool,
    /// Whether the owner turned the inbox's calendar off.
    calendar_disabled: bool,
    /// Whether a calendar account has been provisioned for the inbox.
    has_calendar_data: bool,
    /// Link creation timestamp in RFC 3339 format.
    created_at: String,
    /// Link last-updated timestamp in RFC 3339 format.
    updated_at: String,
}

impl<S: EmailUserService> GraphqlEmailLink<S> {
    /// Attach the authenticated identity for lazy sender discovery.
    pub fn new(link: UserEmailLink, service: Arc<S>, viewer: MacroUserIdStr<'static>) -> Self {
        let mut settings = link.settings;
        let alias_signatures = std::mem::take(&mut settings.alias_signatures)
            .into_iter()
            .map(GraphqlEmailAliasSignature::from)
            .collect();
        Self {
            service,
            viewer,
            link_id: link.id,
            draft_is_signal: link.draft_is_signal,
            id: ID(link.id.to_string()),
            macro_id: link.macro_id.to_string(),
            email_address: link.email_address.0.as_ref().to_owned(),
            photo_url: link.photo_url,
            provider: link.provider.into(),
            is_sync_active: link.is_sync_active,
            sync_status: link.sync_status.into(),
            needs_reauth: link.needs_reauth,
            settings: settings.into(),
            alias_signatures,
            sender_name: link.sender_name.map(SenderDisplayName::into_string),
            is_primary: link.is_primary,
            needs_calendar_permission: link.needs_calendar_permission,
            calendar_disabled: link.calendar_disabled,
            has_calendar_data: link.has_calendar_data,
            created_at: link.created_at.to_rfc3339(),
            updated_at: link.updated_at.to_rfc3339(),
        }
    }
}

/// Sent-mail correspondence score for one email recipient.
#[derive(SimpleObject)]
pub struct GraphqlEmailRecipientScore {
    /// Canonical Macro user identifier (`macro|<email>`).
    user_id: String,
    /// Exponential-decay effective correspondence timestamp in Unix
    /// milliseconds (30-day half-life; `To` weighted 1.0, `Cc`/`Bcc` 0.5).
    /// Larger values rank higher in email recipient suggestions.
    frecency_ms: f64,
    /// Timestamp in Unix milliseconds of the most recent sent message to this
    /// recipient within the bounded sent-message window.
    last_sent_ms: f64,
}

impl From<EmailRecipientScore> for GraphqlEmailRecipientScore {
    fn from(score: EmailRecipientScore) -> Self {
        Self {
            user_id: score.user_id.to_string(),
            frecency_ms: score.frecency_ms as f64,
            last_sent_ms: score.last_sent_ms as f64,
        }
    }
}
