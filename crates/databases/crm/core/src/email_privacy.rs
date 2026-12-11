//! CRM access is independent of permission to contribute a mailbox.

/// Pure mailbox-domain exclusion policy over repository-supplied facts.
pub mod mailbox_domains;

use entity_access_core::models::MemberTeamRole;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use super::{
    auth::CrmTeamReceipt,
    email_policy_api::EmailPolicyActor,
    email_rules::EmailContributionMode,
    model::{CrmError, MailboxDomainConflict},
};

/// Shared with the web registry; missing flags remain off in every environment.
pub const ENABLE_CRM_MULTI_INBOX: feature_flags_core::Flag =
    feature_flags_core::flags::ENABLE_CRM_MULTI_INBOX;

/// Rollout availability for opting in secondary and promoted shared inboxes,
/// independent of authorization. Stored grants remain readable and revocable
/// even when this gate is off.
/// `async_trait` allows the service to inject this port through `Arc<dyn MultiInboxEmailGate>`.
#[async_trait::async_trait]
pub trait MultiInboxEmailGate: std::fmt::Debug + Send + Sync {
    /// Missing or unavailable flag evaluation must return false.
    async fn enabled_for(&self, caller: macro_user_id::user_id::MacroUserIdStr<'_>) -> bool;
}

/// Rollout availability for thread-exclusion writes, independent of authorization.
/// `async_trait` allows the service to inject this port through `Arc<dyn ThreadExclusionGate>`.
#[async_trait::async_trait]
pub trait ThreadExclusionGate: std::fmt::Debug + Send + Sync {
    /// Missing or unavailable flag evaluation must return false.
    async fn enabled_for(&self, caller: macro_user_id::user_id::MacroUserIdStr<'_>) -> bool;
}

/// The audience affected by a domain exclusion.
#[derive(Debug, Clone, Copy, Deserialize, Serialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EmailBlockScope {
    /// All contributions to the team CRM.
    Team,
    /// Only contributions from the acting user's mailbox.
    Personal,
}

/// Whether a CRM email consent row belongs to a team member's mailbox or a promoted shared inbox.
#[derive(Debug, Clone, Copy, Default, Deserialize, Serialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EmailConsentOwnerKind {
    /// A mailbox owned by one team member (`email_links.macro_id = team_user.user_id`).
    #[default]
    Member,
    /// A promoted shared inbox (`email_links.macro_id = promoted_shared_mailboxes.macro_id`).
    Shared,
}

impl EmailConsentOwnerKind {
    /// Canonical database value stored in `owner_kind`.
    pub const fn as_db_str(self) -> &'static str {
        match self {
            Self::Member => "member",
            Self::Shared => "shared",
        }
    }

    /// Parse a stored `owner_kind` value.
    pub fn from_db_str(value: &str) -> Result<Self, CrmError> {
        match value {
            "member" => Ok(Self::Member),
            "shared" => Ok(Self::Shared),
            other => Err(CrmError::StorageLayerError(anyhow::anyhow!(
                "invalid crm email consent owner_kind: {other}"
            ))),
        }
    }
}

/// One connected mailbox owned by the caller, with its CRM sharing state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct EmailPrivacyMailbox {
    /// Exact connection identifier (`email_links.id`).
    pub link_id: Uuid,
    /// Mailbox address.
    pub email_address: String,
    /// True when this is the member's primary sign-in mailbox.
    pub is_primary: bool,
    /// Whether this mailbox currently shares with the team's CRM.
    pub enabled: bool,
    /// Current contribution scope (`all` or `selected`).
    pub mode: EmailContributionMode,
    /// Whether the caller may enable sharing for this mailbox right now.
    pub can_enable: bool,
}

/// One promoted shared inbox visible in the team's CRM settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct SharedInboxPrivacy {
    /// Exact connection identifier (`email_links.id`).
    pub link_id: Uuid,
    /// Shared mailbox address.
    pub email_address: String,
    /// Whether this shared inbox currently shares with the team's CRM.
    pub enabled: bool,
    /// Current contribution scope (`all` or `selected`).
    pub mode: EmailContributionMode,
    /// Whether the caller holds a live `macro_user_links` delegate edge to this inbox.
    pub is_connected: bool,
    /// Whether the caller may enroll this shared inbox or edit its rules.
    pub can_manage: bool,
    /// Whether the caller may stop this shared inbox from sharing.
    pub can_stop: bool,
}

/// Repository facts about one mailbox target, used by domain authorization.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmailMailboxTarget {
    /// Exact connection identifier (`email_links.id`).
    pub link_id: Uuid,
    /// Owner stored in `email_links.macro_id` (`member` user_id or `shared` macro_id).
    pub owner_id: String,
    /// Member mailbox vs promoted shared inbox.
    pub owner_kind: EmailConsentOwnerKind,
    /// Mailbox email address.
    pub email_address: String,
    /// True when `owner_kind == Member` and `email_links.is_primary`.
    pub is_primary: bool,
    /// True when the link is live (`deleting_at IS NULL`, not disconnecting, not needs_reauth).
    pub connected: bool,
    /// True when the caller is a live `macro_user_links` delegate (meaningful for `Shared`).
    pub caller_connected: bool,
    /// True when the team currently has an active (`enabled OR selected_enabled`) consent row.
    pub actively_sharing: bool,
    /// True when the team has any consent row (active or withdrawn) for `(owner_id, owner_kind, link_id)`.
    pub has_consent_row: bool,
}

/// Domain-authorized capabilities passed from the service to privacy storage.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EmailPrivacyWriteOptions {
    /// Whether opting in a non-primary or promoted shared inbox is enabled for this caller.
    pub allow_multi_inbox: bool,
    /// Whether the caller holds a team admin or owner role (rechecked under lock in storage).
    pub caller_is_admin: bool,
}

/// Current consent and exclusions, readable by any team member.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct EmailPrivacySettings {
    /// Whether this exact mailbox has explicit contribution consent.
    pub enabled: bool,
    /// The primary mailbox that would contribute; absent before email connection.
    pub mailbox_email: Option<String>,
    /// Exact current primary connection; clients bind opt-in to this identifier.
    pub mailbox_link_id: Option<Uuid>,
    /// Domains excluded across the team, including legacy company exclusions.
    pub team_domains: Vec<String>,
    /// Domains excluded only for the caller's contributions.
    pub personal_domains: Vec<String>,
    /// Existing team exclusions that cover a connected member's whole mailbox.
    pub team_domain_warnings: std::collections::BTreeMap<String, MailboxDomainConflict>,
    /// Existing personal exclusions that cover the caller's whole mailbox.
    pub personal_domain_warnings: std::collections::BTreeMap<String, MailboxDomainConflict>,
    /// Team domains listed because their company is archived, mapped to that
    /// company. They can't be removed until the company is restored. Empty for
    /// members, who can't see archived companies.
    pub archived_team_domains: std::collections::BTreeMap<String, Uuid>,
    /// Whether the caller can remove a team exclusion.
    pub can_remove_team_domains: bool,
    /// Whether opting in secondary and promoted shared inboxes is enabled for the caller.
    pub multi_inbox_available: bool,
    /// All of the caller's connected mailboxes with their individual CRM sharing state.
    pub mailboxes: Vec<EmailPrivacyMailbox>,
    /// Promoted shared inboxes enrolled for the team or enrollable by the caller.
    pub shared_inboxes: Vec<SharedInboxPrivacy>,
}

/// Current mailbox consent without loading domain exclusion lists.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct EmailContributionConsent {
    /// Whether this exact mailbox has explicit contribution consent.
    pub enabled: bool,
    /// The primary (or requested) mailbox that would contribute, if connected.
    pub mailbox_email: Option<String>,
    /// Exact current primary (or requested) mailbox connection.
    pub mailbox_link_id: Option<Uuid>,
    /// Every mailbox accessible to the caller (own or connected shared inbox) currently sharing with the team's CRM.
    pub shared_link_ids: Vec<Uuid>,
}

/// An explicitly consented primary mailbox for a current team member.
#[derive(Debug, Clone)]
pub struct EmailContributionMailbox {
    /// The exact email account covered by consent.
    pub link_id: Uuid,
    /// The connected mailbox address.
    pub email_address: String,
}

/// One private thread from the caller's own mailbox, never a teammate's copy.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ExcludedEmailThread {
    /// Mailbox-local thread identity.
    pub thread_id: Uuid,
    /// Exact mailbox containing this copy.
    pub link_id: Uuid,
    /// Current subject, for the owner's privacy settings.
    pub subject: Option<String>,
}

/// A bounded page of the caller's private threads, ordered by thread ID.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ExcludedEmailThreads {
    /// At most fifty exclusions.
    pub threads: Vec<ExcludedEmailThread>,
    /// Pass as `after` to read the next page.
    pub next_cursor: Option<Uuid>,
}

/// One explicit privacy change, avoiding lost updates to whole blocklists.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum EmailPrivacyChange {
    /// Hold back or restore only the caller's contribution of one thread.
    SetThreadExclusion {
        /// Must belong to a mailbox owned by the authenticated member.
        thread_id: Uuid,
        /// False removes this exception; consent and other exclusions still apply.
        excluded: bool,
    },
    /// Consent covers all available past and future emails in the primary mailbox.
    SetConsent {
        /// False withdraws this mailbox's CRM contribution without deleting records.
        enabled: bool,
        /// Required when enabling; must match the displayed primary connection.
        link_id: Option<Uuid>,
    },
    /// Add a domain and its subdomains to an exclusion list.
    AddDomain {
        /// Which contributions the exclusion affects.
        scope: EmailBlockScope,
        /// Bare company domain.
        domain: String,
    },
    /// Remove an exclusion; other exclusions still apply.
    RemoveDomain {
        /// Which list to edit.
        scope: EmailBlockScope,
        /// Bare company domain.
        domain: String,
    },
}

/// Persistence of consent and blocklists. Writes also schedule eligible backfill.
pub trait EmailPrivacyRepository: Clone + Send + Sync + 'static {
    /// Read only this member's mailbox consent, without domain lists.
    /// When `link_id` is `Some`, inspects that specific mailbox if owned by `user`
    /// or a connected promoted shared inbox in `team`.
    fn email_consent(
        &self,
        team: Uuid,
        user: &str,
        link_id: Option<Uuid>,
    ) -> impl Future<Output = Result<EmailContributionConsent, CrmError>> + Send;

    /// Same as [`email_consent`](Self::email_consent), allowing team admins/owners
    /// to inspect an actively enrolled promoted shared inbox even when not connected.
    fn email_consent_for_caller(
        &self,
        team: Uuid,
        user: &str,
        link_id: Option<Uuid>,
        _caller_is_admin: bool,
    ) -> impl Future<Output = Result<EmailContributionConsent, CrmError>> + Send {
        self.email_consent(team, user, link_id)
    }

    /// Resolve repository facts for one mailbox target (member or promoted shared inbox)
    /// visible to `caller` in `team`. `None` resolves the caller's primary mailbox.
    fn resolve_email_mailbox(
        &self,
        _team: Uuid,
        _caller: &str,
        _link_id: Option<Uuid>,
    ) -> impl Future<Output = Result<Option<EmailMailboxTarget>, CrmError>> + Send {
        async { Ok(None) }
    }

    /// List only this member's exclusions, with an exclusive thread-ID cursor.
    fn excluded_email_threads(
        &self,
        team: Uuid,
        user: &str,
        after: Option<Uuid>,
        thread_id: Option<uuid::Uuid>,
    ) -> impl Future<Output = Result<ExcludedEmailThreads, CrmError>> + Send;

    /// Return a mailbox only when primary, currently in the team, and consented.
    fn contribution_mailbox(
        &self,
        team: Uuid,
        user: &str,
    ) -> impl Future<Output = Result<Option<EmailContributionMailbox>, CrmError>> + Send;

    /// Read only the caller's personal settings and the team's shared list.
    fn email_privacy(
        &self,
        team: Uuid,
        user: &str,
    ) -> impl Future<Output = Result<EmailPrivacySettings, CrmError>> + Send;

    /// Persist a change atomically with its backfill request. Thread changes
    /// must verify mailbox ownership by this member within that transaction.
    /// Domain additions must apply the domain mailbox guard to current primary
    /// and actively-sharing mailboxes in the affected scope before writing. A withdrawal
    /// that stops sharing records it in the sharing history as `actor`'s.
    fn change_email_privacy(
        &self,
        team: Uuid,
        user: &str,
        actor: &EmailPolicyActor,
        change: EmailPrivacyChange,
    ) -> impl Future<Output = Result<(), CrmError>> + Send;

    /// Persist a privacy change with domain-authorized multi-inbox and admin capabilities.
    fn change_email_privacy_with_options(
        &self,
        team: Uuid,
        user: &str,
        actor: &EmailPolicyActor,
        _options: EmailPrivacyWriteOptions,
        change: EmailPrivacyChange,
    ) -> impl Future<Output = Result<(), CrmError>> + Send {
        self.change_email_privacy(team, user, actor, change)
    }

    /// Admission check before metadata enrichment or contact ingestion:
    /// mailbox, membership, consent, the contact's domain and, for a selected
    /// mailbox, whether the address matches its selection. It reads no
    /// message history; population checks eligible history in its own
    /// transaction.
    fn may_contribute_contact(
        &self,
        team: Uuid,
        link: Uuid,
        email: &str,
    ) -> impl Future<Output = Result<bool, CrmError>> + Send;
}

/// Authorized user-facing privacy operations.
pub trait EmailPrivacyService: Clone + Send + Sync + 'static {
    /// Read only the authenticated member's mailbox consent (or a specific mailbox when `link_id` is given).
    fn email_consent(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        link_id: Option<Uuid>,
    ) -> impl Future<Output = Result<EmailContributionConsent, CrmError>> + Send;

    /// List the authenticated mailbox owner's private threads.
    fn excluded_email_threads(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        after: Option<Uuid>,
        thread_id: Option<uuid::Uuid>,
    ) -> impl Future<Output = Result<ExcludedEmailThreads, CrmError>> + Send;

    /// Trusted background workers must resolve consent before historical fan-out.
    fn contribution_mailbox(
        &self,
        team: Uuid,
        user: &str,
    ) -> impl Future<Output = Result<Option<EmailContributionMailbox>, CrmError>> + Send;

    /// Read the caller's contribution state.
    fn email_privacy(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
    ) -> impl Future<Output = Result<EmailPrivacySettings, CrmError>> + Send;

    /// Members may add team blocks; only team admins/owners may remove them.
    /// `actor` is the verified provenance a withdrawal is recorded with.
    fn change_email_privacy(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        actor: &EmailPolicyActor,
        change: EmailPrivacyChange,
    ) -> impl Future<Output = Result<EmailPrivacySettings, CrmError>> + Send;
}
