//! Port for persistence operations on CRM companies.

use crate::import_requests::{ImportMark, ImportReceipt, ImportRecordKind, ImportRequest};
use crate::model::{
    CrmBlockedDomain, CrmCompanyContactsPage, CrmCompanyContactsQuery, CrmCompanyForSoup,
    CrmCompanyWithContacts, CrmContact, CrmContactDetail, CrmError, CrmScopePrecheck,
    CrmTeamSettings, CrmTeamSettingsPatch, DepopulateContactOutcome, DomainMetadata,
    SharedAddressContact,
};
use chrono::{DateTime, Utc};

/// Input for [`CompaniesRepository::create_contact_with_domain_company`].
#[derive(Debug, Clone, Copy)]
pub struct NewDomainContact<'a> {
    /// Normalized domain for the company to find or create.
    pub domain: &'a str,
    /// Display name for a newly created company.
    pub company_name: &'a str,
    /// Normalized email address for the new contact.
    pub email: &'a str,
    /// Display name for the new contact.
    pub contact_name: &'a str,
    /// Interaction seed timestamp for newly created rows.
    pub now: DateTime<Utc>,
    /// Authenticated member creating the record, if any.
    pub actor: Option<&'a str>,
}

/// Maximum number of explicit company IDs admitted for
/// [`CrmCompanyHiddenFilter::IncludeHidden`].
///
/// Matches the `<= 500` SQL bound on `$5::bool IS NULL` in both
/// `list_companies_for_soup.sql` (where `> 500` takes the unfenced
/// `crm_companies_team_hidden_id_idx` branch) and `list_companies_by_name.sql`
/// (which keeps its `OFFSET 0` PK fence and coerces `> 500` to `hidden = FALSE`),
/// as well as `PrimarySoupItemLoader`'s batch limit.
pub const MAX_EXACT_ID_INCLUDE_HIDDEN: usize = 500;

/// Which archived state (`crm_companies.hidden`) a Soup company listing returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CrmCompanyHiddenFilter {
    /// Active (non-archived) companies only (`hidden = FALSE`). Default for lists and search.
    #[default]
    VisibleOnly,
    /// Archived companies only (`hidden = TRUE`). Requires a team admin or owner role.
    HiddenOnly,
    /// Both active and archived companies for bounded explicit-ID lookups
    /// (`1..=MAX_EXACT_ID_INCLUDE_HIDDEN`).
    ///
    /// [`crate::service::CrmService::list_companies_for_soup`] admits this only
    /// when `1..=MAX_EXACT_ID_INCLUDE_HIDDEN` ids are supplied and the caller
    /// holds a team admin or owner role; otherwise it narrows to
    /// [`Self::VisibleOnly`].
    IncludeHidden,
}

impl CrmCompanyHiddenFilter {
    /// SQL `$5` parameter for `list_companies_for_soup.sql` and
    /// `list_companies_by_name.sql`: `Some(false)` for active only, `Some(true)`
    /// for archived only, `None` to accept both on explicit-ID branches.
    pub fn as_sql_param(self) -> Option<bool> {
        match self {
            Self::VisibleOnly => Some(false),
            Self::HiddenOnly => Some(true),
            Self::IncludeHidden => None,
        }
    }
}
/// Sort order for [`CompaniesRepository::list_companies_for_soup_for_viewer`]. All
/// variants tiebreak on `id DESC` for deterministic pagination. The two
/// `Viewed*` variants require a `user_id` (the `UserHistory` join is
/// per-user); rows the user has never opened sort to NULL (`ViewedAt`
/// drops them to the bottom; `ViewedUpdated` falls back to
/// `last_interaction`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrmCompanyListSort {
    /// Sort by `crm_companies.last_interaction` DESC.
    UpdatedAt,
    /// Sort by `crm_companies.first_interaction` DESC.
    CreatedAt,
    /// Sort by the user's `UserHistory."updatedAt"` DESC (when this user
    /// last opened the company). Unviewed rows sort to NULL (bottom).
    ViewedAt,
    /// Sort by `COALESCE(UserHistory."updatedAt", last_interaction)` DESC
    /// — recently viewed bubble up, with a graceful fallback to
    /// activity recency for unviewed rows.
    ViewedUpdated,
    /// Sort by the name the list shows, case-insensitively in ICU's root
    /// collation, as Soup's name sort orders other items: a company's name,
    /// else its primary domain; a contact's name, else its primary address.
    /// Records with neither sort last in both directions, and equal names
    /// tiebreak on `last_interaction DESC`, then `id DESC`.
    Name {
        /// A to Z when true, Z to A otherwise.
        ascending: bool,
    },
}

/// Keyset cursor for [`CompaniesRepository::list_companies_for_soup_for_viewer`].
/// Carries the sort timestamp + id of the previous soup page's last row
/// so the next page seeks strictly past it. `None` = first page.
#[derive(Debug, Clone)]
pub struct CrmCompanySoupCursor {
    /// Sort timestamp of the previous page's last row, expressed in the
    /// sort method's units: `first_interaction` for `CreatedAt`,
    /// `last_interaction` for `UpdatedAt` and `Name`,
    /// `UserHistory."updatedAt"` for `ViewedAt`, and
    /// `COALESCE(uh."updatedAt", last_interaction)` for `ViewedUpdated`.
    pub last_sort_ts: DateTime<Utc>,
    /// Id of the previous page's last row; tiebreaks equal timestamps.
    pub last_id: uuid::Uuid,
    /// The previous page's last name under a `Name` sort, as the list shows
    /// it (`None` for a record without one); timestamp sorts ignore it.
    pub last_name: Option<String>,
}

/// Target company and archive-visibility scope when adding a contact under an
/// existing company.
#[derive(Debug, Clone, Copy)]
pub struct ContactCompanyTarget {
    /// Owning team of the company.
    pub team_id: uuid::Uuid,
    /// Company to attach the contact to.
    pub company_id: uuid::Uuid,
    /// Whether an admin/owner caller may target a hidden (archived) company.
    pub include_hidden: bool,
}

/// Optional replay identity, import receipt, and authenticated creator for a
/// manual CRM record creation.
#[derive(Debug, Clone, Default)]
pub struct ManualCreateOptions<'a> {
    /// Record ID to insert or replay when already present.
    pub id: Option<uuid::Uuid>,
    /// Import request receipt to stamp in the same transaction.
    pub import: Option<ImportMark>,
    /// Authenticated member for creator attribution and private replay checks.
    pub actor: Option<&'a str>,
    /// Revalidate `actor`'s live CRM access inside the transaction (`team_user`
    /// `FOR SHARE` held until commit) when no `import` receipt does so.
    pub recheck_member_access: bool,
    /// Keep the new record to `actor`, whom the caller checked with
    /// [`crate::record_visibility::authoring_actor`]: the write takes both team
    /// privacy locks exclusively and stores the record private as
    /// [`crate::record_visibility::RecordVisibilityFacts::private_at_creation`]
    /// decides. A replay returns the record as it is.
    pub private: bool,
    /// A new contact's own fields beyond its name and address; a company
    /// ignores them.
    pub contact: NewContactFields,
}

/// A new contact's role, LinkedIn profile and phone numbers, already
/// normalized and validated, stored with the contact in its transaction.
#[derive(Debug, Clone, Default)]
pub struct NewContactFields {
    /// Trimmed on one line, as a role edit stores it.
    pub role: Option<String>,
    /// `https://www.linkedin.com/in/<slug>`, as a LinkedIn edit stores it.
    pub linkedin_url: Option<String>,
    /// Distinct numbers, in the order given.
    pub phones: Vec<phone_number::PhoneNumber>,
}

/// Fresh team membership, CRM permission, and monotonic team visibility
/// revision for retiring client caches without a permission cache.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CrmMemberAuthority {
    /// Current team of the authenticated viewer.
    pub team_id: uuid::Uuid,
    /// Whether the viewer currently has CRM access on that team.
    pub allowed: bool,
    /// Monotonic visibility-loss counter for this viewer: the team's
    /// (`team_crm_settings.visibility_revision`) less the losses the viewer
    /// caused, present only while `allowed` holds so denied members cannot
    /// observe visibility-loss activity on the team.
    visibility_revision: Option<u64>,
}

impl CrmMemberAuthority {
    /// Construct a viewer authority snapshot, redacting `visibility_revision`
    /// whenever CRM access is denied.
    pub fn new(team_id: uuid::Uuid, allowed: bool, visibility_revision: u64) -> Self {
        Self {
            team_id,
            allowed,
            visibility_revision: allowed.then_some(visibility_revision),
        }
    }

    /// Monotonic team visibility-loss counter, present only when `self.allowed` is `true`.
    pub fn visibility_revision(&self) -> Option<u64> {
        self.visibility_revision
    }
}

/// The people a company's archive or restore reaches.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CompanyHiddenPeople {
    /// Team people it archived, or on a restore every Team person, whom the
    /// company's viewers see with it.
    pub team: Vec<uuid::Uuid>,
    /// Private people at the company, the actor's and other members', whom
    /// it archives or restores for their owner, each with that owner, the
    /// only one who sees them.
    pub private: Vec<(uuid::Uuid, String)>,
}

/// The CompaniesRepository defines persistence operations for CRM
/// companies and their associated domains.
pub trait CompaniesRepository:
    super::contact_phones::ContactPhonesRepository
    + super::email_privacy::EmailPrivacyRepository
    + super::auth::CrmMemberAccess
{
    /// Current membership, effective CRM access, and team visibility revision,
    /// without a permission cache.
    fn current_member_authority(
        &self,
        user_id: &str,
    ) -> impl Future<Output = Result<Option<CrmMemberAuthority>, CrmError>> + Send;

    /// Current membership and effective CRM access, without a permission cache.
    fn current_member_access(
        &self,
        user_id: &str,
    ) -> impl Future<Output = Result<Option<(uuid::Uuid, bool)>, CrmError>> + Send {
        async move {
            Ok(self
                .current_member_authority(user_id)
                .await?
                .map(|authority| (authority.team_id, authority.allowed)))
        }
    }

    /// List authorized contacts across the viewer's teams. Apply visibility and
    /// predicates before choosing one record per lowercased full email (latest
    /// interaction, then highest ID). Deduplicate before seeking/limiting. An
    /// ID-only filter is exact hydration and retains each requested record.
    fn list_contacts_for_soup(
        &self,
        scope: super::contact_listing::CrmContactListScope<'_>,
        viewer_id: &str,
        query: &super::contact_listing::CrmContactListQuery,
    ) -> impl Future<Output = Result<Vec<super::contact_listing::CrmContactForSoup>, CrmError>> + Send;

    /// Resolve `record` to the records its associated items match, under the
    /// same visibility as the scope's contact listings: the viewer must belong
    /// to the team, and hidden companies and contacts are visible only to its
    /// admins and owners. Email consent and exclusions do not hide records.
    /// `None` when the record is not visible.
    fn resolve_association(
        &self,
        scope: super::contact_listing::CrmContactListScope<'_>,
        record: super::association::CrmAssociation,
    ) -> impl Future<Output = Result<Option<super::association::CrmRecordAssociation>, CrmError>> + Send;

    /// Resolve the complete activity scope with no contact email deduplication.
    /// Membership gates rows; hidden records never participate.
    fn resolve_activity(
        &self,
        scope: super::contact_listing::CrmContactListScope<'_>,
    ) -> impl Future<Output = Result<super::association::CrmRecordAssociation, CrmError>> + Send;

    /// Previews of the companies in `company_ids` that `viewer_id` may open,
    /// each as [`Self::get_company_for_team_for_viewer`] titles it after the access
    /// check: the viewer has current membership and effective CRM access on
    /// the company's team, and a hidden company
    /// is visible only to that team's admins and owners. Others are left out.
    fn preview_companies(
        &self,
        viewer_id: &str,
        company_ids: &[uuid::Uuid],
    ) -> impl Future<Output = Result<Vec<super::previews::CrmCompanyPreview>, CrmError>> + Send;

    /// Previews of the contacts in `contact_ids` that `viewer_id` may open,
    /// with [`Self::get_contact_for_team_for_viewer`]'s visibility after the access
    /// check: the viewer has current membership and effective CRM access on
    /// the contact's team, and a hidden contact,
    /// or one under a hidden company, is visible only to its admins and
    /// owners. Others are left out.
    fn preview_contacts(
        &self,
        viewer_id: &str,
        contact_ids: &[uuid::Uuid],
    ) -> impl Future<Output = Result<Vec<super::previews::CrmContactPreview>, CrmError>> + Send;

    /// The items of `entity_types` whose Companies property names a company,
    /// or whose Contacts property names a contact, of the activity scope that
    /// [`Self::resolve_activity`] reads. Not authorized: each item reaches a
    /// caller only through its own source query.
    fn activity_property_edges(
        &self,
        scope: super::contact_listing::CrmContactListScope<'_>,
        entity_types: &[properties_types::EntityType],
    ) -> impl Future<Output = Result<Vec<super::association::CrmActivityEdge>, CrmError>> + Send;

    /// Recover live-mail hints from currently eligible stored messages. The
    /// write must still recheck eligibility; this read grants no authority.
    fn live_contact_interactions(
        &self,
        team: uuid::Uuid,
        link: uuid::Uuid,
        email: &str,
    ) -> impl Future<
        Output = Result<Option<crate::email_policy_work::EmailPolicyInteraction>, CrmError>,
    > + Send;

    /// Idempotently ingest eligible stored mailbox history for a contact.
    /// The transaction rechecks current team membership, explicit consent for
    /// this exact primary mailbox, and both team and contributor exclusions.
    /// A blocked participant (including a subdomain) excludes the whole thread.
    /// Legacy company `email_sync = false` is also a team exclusion.
    /// Privacy changes serialize with writers so already queued jobs cannot
    /// bypass a withdrawal or newly added exclusion. Ineligible work no-ops.
    ///
    /// Queued `first_at`, `last_at`, and `is_sent` are hints, not authority:
    /// derive timestamps and direction from currently eligible stored messages.
    /// Only eligible sent history can create a company. Received-only history
    /// may update an existing company but cannot move its first interaction.
    /// Contact/source upserts and company changes commit atomically; names use
    /// the first non-NULL value. Existing company/contact records are preserved
    /// when consent or exclusions change.
    ///
    /// `domain` and `email` are normalized to lowercase. The caller admits work
    /// before metadata enrichment; this repository rechecks before persistence.
    #[allow(clippy::too_many_arguments)]
    fn populate_contact(
        &self,
        team_id: &uuid::Uuid,
        link_id: &uuid::Uuid,
        domain: &str,
        email: &str,
        name: Option<&str>,
        first_at: DateTime<Utc>,
        last_at: DateTime<Utc>,
        is_sent: bool,
    ) -> impl Future<Output = Result<(), CrmError>> + Send;

    /// Files a personal-provider address (gmail.com etc.), preserving an existing
    /// manual company choice, the counterpart of [`populate_contact`] for
    /// domains no company may own. In one transaction, under the same
    /// per-`(team, lower(domain))` advisory lock:
    ///
    /// 1. No-ops when the mailbox has not consented, the team keeps personal
    ///    emails out (`exclude_personal_emails`, the default), or the
    ///    domain is on the team's blocklist.
    /// 2. Resolve a unique `(team, lower(email))` across all companies and hidden
    ///    rows; skip ambiguous identities. Merge interactions on that ID without
    ///    changing its company or archive state. Only sent mail creates a missing
    ///    contact, initially without a company.
    /// 3. Records the `crm_contact_sources` row for `link_id`.
    ///
    /// [`populate_contact`]: CompaniesRepository::populate_contact
    fn populate_unfiled_contact(
        &self,
        team_id: &uuid::Uuid,
        link_id: &uuid::Uuid,
        domain: &str,
        email: &str,
        name: Option<&str>,
    ) -> impl Future<Output = Result<(), CrmError>> + Send;

    /// Manually creates a contact for `team_id` without a company, with
    /// a display `name` and an optional `email` (any domain). Returns
    /// [`CrmError::CrmDisabledForTeam`] when the team no longer exists and
    /// [`CrmError::ContactAlreadyExistsForCompany`] when the team
    /// already has a company-less contact for the email. The row is
    /// `manually_created`, so link teardown never deletes it.
    fn create_contact_for_team(
        &self,
        team_id: &uuid::Uuid,
        email: Option<&str>,
        name: &str,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<CrmContact, CrmError>> + Send {
        self.create_contact_for_team_with_id(
            team_id,
            email,
            name,
            now,
            ManualCreateOptions::default(),
        )
    }

    /// Create a manual record, reusing the same ID on replay when supplied.
    /// `options.import` stamps an import request's receipt in the same transaction.
    /// `options.actor` is the authenticated member: stamp it as creator and refuse
    /// another member's private record or private parent on replay.
    fn create_contact_for_team_with_id(
        &self,
        team_id: &uuid::Uuid,
        email: Option<&str>,
        name: &str,
        now: DateTime<Utc>,
        options: ManualCreateOptions<'_>,
    ) -> impl Future<Output = Result<CrmContact, CrmError>> + Send;

    /// [`Self::create_contact_for_team`] for an address on a company domain:
    /// files the contact under the team's company for the address's domain,
    /// creating that company as [`Self::populate_contact`] does when the team
    /// has none (no name of its own, not `manually_created`, interactions
    /// seeded from `now`). For Team companies, the contact stays without a
    /// company when the team blocks the domain or its company is hidden; for
    /// the caller's own private company, an active company links the contact
    /// even when its domain is blocked and an archived one returns
    /// [`CrmError::CompanyHidden`]. Returns
    /// [`CrmError::ContactAlreadyExistsForCompany`] when that company, or a
    /// contact without a company, already has the address. Records no mailbox
    /// source and reads no mail. A company privately reserved by another member
    /// returns [`CrmError::CompanyDomainTaken`] with no holder, as an archived
    /// company does, including when mail is blocked.
    /// The caller rules out personal and generic
    /// provider domains and ensures directory metadata for the domain.
    fn create_contact_for_email_domain(
        &self,
        team_id: &uuid::Uuid,
        email: &str,
        name: &str,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<CrmContact, CrmError>> + Send {
        self.create_contact_for_email_domain_with_id(
            team_id,
            email,
            name,
            now,
            ManualCreateOptions::default(),
        )
    }

    /// Create a manual record, reusing the same ID on replay when supplied.
    /// `options.import` stamps an import request's receipt in the same transaction.
    /// `options.actor` is the authenticated member: stamp it as creator and refuse
    /// another member's private record or private parent on replay.
    fn create_contact_for_email_domain_with_id(
        &self,
        team_id: &uuid::Uuid,
        email: &str,
        name: &str,
        now: DateTime<Utc>,
        options: ManualCreateOptions<'_>,
    ) -> impl Future<Output = Result<CrmContact, CrmError>> + Send;

    /// Atomically resolves or creates an active visible company for
    /// `contact.domain`, seeds a pending `crm_domain_directory` row when a new
    /// company is created, and inserts a `manually_created` UUIDv7 contact
    /// under it in one transaction. Checks private-domain and
    /// private-contact-email reservations under the privacy and domain locks
    /// and rechecks `contact.actor`'s CRM access under a `FOR SHARE` lock on
    /// `team_user` held until commit, so a refused reservation or concurrent
    /// access revocation leaves no company, contact, or directory row behind.
    /// Returns the created contact and whether the company was newly created.
    fn create_contact_with_domain_company(
        &self,
        team_id: &uuid::Uuid,
        contact: NewDomainContact<'_>,
    ) -> impl Future<Output = Result<(CrmContact, bool), CrmError>> + Send;

    /// The domains `team_id` keeps out of email sync, alphabetically, omitting
    /// archive-derived blocks owned by another member's private company.
    fn list_blocked_domains_for_viewer(
        &self,
        team_id: &uuid::Uuid,
        actor: Option<&str>,
    ) -> impl Future<Output = Result<Vec<CrmBlockedDomain>, CrmError>> + Send;

    /// Adds `domain` (lowercase) to the team's contribution exclusions.
    /// Preserves company/contact records and archive state. Idempotent.
    /// Applies the domain mailbox guard against every member's connected
    /// primary mailbox inside the write transaction.
    fn block_domain(
        &self,
        team_id: &uuid::Uuid,
        domain: &str,
    ) -> impl Future<Output = Result<(), CrmError>> + Send;

    /// Removes a team contribution exclusion (preserving archive exclusions
    /// owned by another member's private archived company) and schedules
    /// consenting members for backfill. Does not restore archived records.
    /// Idempotent.
    fn unblock_domain_for_viewer(
        &self,
        team_id: &uuid::Uuid,
        domain: &str,
        actor: Option<&str>,
    ) -> impl Future<Output = Result<(), CrmError>> + Send;

    /// Creates a team-owned company by name, optionally with a domain.
    /// Retains the parent-team lifecycle lock, serializes domains with populate,
    /// and returns [`CrmError::CompanyAlreadyExistsForTeam`] for a domain
    /// already tracked by the team. Without a domain, creates no directory or
    /// domain rows. Names need not be unique. The caller validates inputs and
    /// ensures directory metadata for any supplied domain.
    ///
    /// Stores the team's name override and manual-creation marker, seeding
    /// interaction timestamps from `now`, then hydrates through
    /// [`Self::get_company_for_team_for_viewer`].
    fn create_company_for_team(
        &self,
        team_id: &uuid::Uuid,
        domain: Option<&str>,
        name: &str,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<CrmCompanyWithContacts, CrmError>> + Send {
        self.create_company_for_team_with_id(
            team_id,
            domain,
            name,
            now,
            ManualCreateOptions::default(),
        )
    }

    /// Create a manual record, reusing the same ID on replay when supplied.
    /// `options.import` stamps an import request's receipt in the same transaction.
    /// `options.actor` supplies creator attribution and private replay checks. An
    /// unknown internal author stays unattributed.
    fn create_company_for_team_with_id(
        &self,
        team_id: &uuid::Uuid,
        domain: Option<&str>,
        name: &str,
        now: DateTime<Utc>,
        options: ManualCreateOptions<'_>,
    ) -> impl Future<Output = Result<CrmCompanyWithContacts, CrmError>> + Send;

    /// Manually creates a contact under `company_id` (scoped to
    /// `team_id`) with a display `name` and an optional `email`. In a single
    /// transaction:
    ///
    /// 1. Requires the team to exist, independently of email contribution.
    /// 2. Locks the company row (`FOR UPDATE`, serializing with the
    ///    hide/un-hide contact cascade) and scopes it to `team_id`.
    ///    Missing, cross-team, or — for `include_hidden = false`
    ///    (member) callers — hidden companies return
    ///    [`CrmError::CompanyNotFoundForTeam`].
    /// 3. Inserts the `crm_contacts` row, inheriting the company's
    ///    current `hidden` (an admin adding a contact to a hidden
    ///    company gets a hidden contact, matching populate's
    ///    inheritance). Returns
    ///    [`CrmError::ContactAlreadyExistsForCompany`] when the company
    ///    already has a contact for the email.
    ///
    /// `email` is normalized to lowercase before storage. Both
    /// interaction endpoints seed from `now`; later populates for the
    /// same `(company, email)` merge real timestamps via LEAST/GREATEST
    /// and keep the manual `name` (first non-NULL name wins).
    ///
    /// The row is stamped `manually_created = TRUE` so the depopulate
    /// orphan cleanup ([`depopulate_contact`] /
    /// [`depopulate_link_in_team`]) never deletes it — manual contacts
    /// have no `crm_contact_sources` rows and would otherwise be
    /// indistinguishable from derived-data orphans.
    ///
    /// [`depopulate_contact`]: CompaniesRepository::depopulate_contact
    /// [`depopulate_link_in_team`]: CompaniesRepository::depopulate_link_in_team
    fn create_contact_for_company(
        &self,
        team_id: &uuid::Uuid,
        company_id: &uuid::Uuid,
        email: Option<&str>,
        name: &str,
        now: DateTime<Utc>,
        include_hidden: bool,
    ) -> impl Future<Output = Result<CrmContact, CrmError>> + Send {
        self.create_contact_for_company_with_id(
            ContactCompanyTarget {
                team_id: *team_id,
                company_id: *company_id,
                include_hidden,
            },
            email,
            name,
            now,
            ManualCreateOptions::default(),
        )
    }

    /// Create a manual record, reusing the same ID on replay when supplied.
    /// `options.import` stamps an import request's receipt in the same transaction.
    /// `options.actor` is the authenticated member: stamp it as creator and refuse
    /// another member's private record or private parent on replay.
    fn create_contact_for_company_with_id(
        &self,
        target: ContactCompanyTarget,
        email: Option<&str>,
        name: &str,
        now: DateTime<Utc>,
        options: ManualCreateOptions<'_>,
    ) -> impl Future<Output = Result<CrmContact, CrmError>> + Send;

    /// Reserve `request` for a record of `kind`, or read its receipt when it
    /// was reserved before (refusing another kind).
    fn reserve_import_request(
        &self,
        request: &ImportRequest,
        kind: ImportRecordKind,
    ) -> impl Future<Output = Result<ImportReceipt, CrmError>> + Send;

    /// The receipt `request` was reserved with for a record of `kind`, if it
    /// was; a receipt of another kind is refused.
    fn read_import_request(
        &self,
        request: &ImportRequest,
        kind: ImportRecordKind,
    ) -> impl Future<Output = Result<Option<ImportReceipt>, CrmError>> + Send;

    /// Finish `request`'s made contact, once its further addresses were
    /// added; the receipt is read under the team row, so a deleted team is
    /// [`CrmError::ImportTeamChanged`].
    fn complete_import_request(
        &self,
        request: &ImportRequest,
        member: Option<&str>,
    ) -> impl Future<Output = Result<(), CrmError>> + Send;

    /// The company or contact `record_id` of `team_id` is now, filtered to
    /// records (and contact parents) visible to `actor`: itself while it is
    /// live, else the survivor it was merged into; `None` once deleted or
    /// invisible to `actor`.
    fn import_record_now_for_viewer(
        &self,
        team_id: &uuid::Uuid,
        kind: ImportRecordKind,
        record_id: &uuid::Uuid,
        actor: Option<&str>,
    ) -> impl Future<Output = Result<Option<uuid::Uuid>, CrmError>> + Send;

    /// Read the cached [`DomainMetadata`] for `domain` from
    /// `crm_domain_directory`, if any. `domain` is matched
    /// case-insensitively. Returns `Ok(None)` when no row exists for
    /// the domain — the caller is expected to resolve via
    /// [`crate::company_metadata_resolver::CompanyMetadataResolver`]
    /// and then [`upsert_domain_metadata`] (or, when the resolver is
    /// unavailable, [`insert_pending_domain`]) before retrying.
    ///
    /// `Some(DomainMetadata { name: None, ... })` is distinct from
    /// `None`: the domain already has an entry, either resolved to
    /// nothing useful (the negative cache) or still pending for the
    /// enrichment worker. Either way callers don't resolve it inline.
    ///
    /// [`upsert_domain_metadata`]: CompaniesRepository::upsert_domain_metadata
    /// [`insert_pending_domain`]: CompaniesRepository::insert_pending_domain
    fn lookup_domain_metadata(
        &self,
        domain: &str,
    ) -> impl Future<Output = Result<Option<DomainMetadata>, CrmError>> + Send;

    /// Store resolved `metadata` for `domain` in `crm_domain_directory`
    /// and stamp it resolved. The directory is a global cache: a
    /// resolved row (whether populated or all-NULL) is first-write-wins
    /// and preserved as-is; a pending row is filled in. `domain` is
    /// lower-cased before storage.
    ///
    /// Idempotent under concurrent calls — racing producers can both
    /// resolve the same domain and both call this method; the second
    /// is a no-op.
    fn upsert_domain_metadata(
        &self,
        domain: &str,
        metadata: &DomainMetadata,
    ) -> impl Future<Output = Result<(), CrmError>> + Send;

    /// Insert a pending `crm_domain_directory` row for `domain` (no
    /// metadata, not resolved) unless the domain already has a row.
    /// Read paths treat it like a negative-cache row; the enrichment
    /// worker claims it through [`claim_pending_domains`].
    ///
    /// [`claim_pending_domains`]: CompaniesRepository::claim_pending_domains
    fn insert_pending_domain(
        &self,
        domain: &str,
    ) -> impl Future<Output = Result<(), CrmError>> + Send;

    /// Claim up to `limit` pending `crm_domain_directory` rows whose
    /// domain some team still tracks, with fewer than `max_attempts`
    /// enrichment attempts and no attempt since `attempted_before`.
    /// Claiming counts an attempt and stamps it now, so concurrent
    /// workers skip the claimed rows until `attempted_before` passes
    /// them. Returns the claimed domains.
    fn claim_pending_domains(
        &self,
        limit: i64,
        max_attempts: i16,
        attempted_before: DateTime<Utc>,
    ) -> impl Future<Output = Result<Vec<String>, CrmError>> + Send;

    /// Reverses [`populate_contact`] for one `(link_id, email)`: drops the
    /// matching `crm_contact_sources` row and deletes what
    /// [`depopulate_link_in_team`] would for that one person, by the same
    /// rule (`mailbox_removal/qualify.sql`). The contact goes when the link
    /// was their only source and nobody made, edited, noted, favorited, set
    /// a reminder on, shared by rule or referenced them or their company.
    /// The company (cascading to `crm_domains`) goes with its last contact
    /// when nobody worked on it either. Archived companies and companies
    /// with `email_sync = false` stay with their people: that flag is the
    /// team's explicit opt-out, and keeping the row makes the choice survive
    /// a teardown so a future populate doesn't re-discover the company in a
    /// "default sync = true" state. Whoever stays loses only this source.
    ///
    /// [`depopulate_link_in_team`]: CompaniesRepository::depopulate_link_in_team
    ///
    /// The whole cascade runs in a single transaction that begins by
    /// acquiring the same advisory lock [`populate_contact`] takes (key
    /// `"{team_id}:{lower(domain)}"`) **before** observing any state, so
    /// a concurrent in-flight populate for the same `(team_id, domain)`
    /// can't slip an uncommitted insert past the existence check.
    ///
    /// No-op when the contact / company / domain is not found for
    /// `(team_id, domain, email)`. `domain` and `email` are matched
    /// case-insensitively.
    ///
    /// Returns which rows the cascade actually deleted, so callers can tell
    /// a real teardown from a no-op — see [`DepopulateContactOutcome`].
    fn depopulate_contact(
        &self,
        team_id: &uuid::Uuid,
        link_id: &uuid::Uuid,
        domain: &str,
        email: &str,
    ) -> impl Future<Output = Result<DepopulateContactOutcome, CrmError>> + Send;

    /// Whether [`depopulate_contact`] would find a contact to act on for
    /// `(team_id, domain, email)`: the same lookup, under the same advisory
    /// lock, with nothing deleted. `false` means `depopulate_contact` is a
    /// no-op for every link in the team.
    fn has_depopulate_target(
        &self,
        team_id: &uuid::Uuid,
        domain: &str,
        email: &str,
    ) -> impl Future<Output = Result<bool, CrmError>> + Send;

    /// Filters `(link_id, email)` pairs down to those that currently have a
    /// `crm_contact_sources` row — i.e. the pairs where this link actually
    /// contributed something [`depopulate_contact`] would tear down.
    ///
    /// Exists so the nightly cleanup job can drop never-tracked contacts
    /// before fanning out a message per candidate: the candidate table is fed
    /// by every message deletion, but CRM only tracks a small subset of
    /// correspondents, so most candidates have nothing to remove.
    ///
    /// `email` is matched case-insensitively against `crm_contacts.email`.
    /// Returns the surviving pairs with their emails lowercased; input order
    /// is not preserved and unmatched pairs are simply absent.
    fn link_contact_pairs_with_sources(
        &self,
        pairs: &[(uuid::Uuid, String)],
    ) -> impl Future<Output = Result<Vec<(uuid::Uuid, String)>, CrmError>> + Send;

    /// Returns every team ID associated with `link_id`.
    ///
    /// When `active_only` is `true`, returns teams with active sharing or
    /// current member ownership (`team_user`). When `active_only` is `false`,
    /// also includes teams holding consent or `crm_contact_sources` rows for
    /// `link_id` so cleanup and mailbox deletion tear down prior teams even
    /// after membership and consent rows are gone.
    fn get_team_ids_for_link(
        &self,
        _link_id: &uuid::Uuid,
        owner_macro_id: &str,
        _active_only: bool,
    ) -> impl Future<Output = Result<Vec<uuid::Uuid>, CrmError>> + Send {
        async move {
            Ok(self
                .get_team_id_for_user(owner_macro_id)
                .await?
                .into_iter()
                .collect())
        }
    }

    /// Bulk counterpart to [`depopulate_contact`]: removes what the link
    /// alone contributed to a single team's CRM rows. In one transaction:
    ///   1. Find what only the link added and nobody worked on, by the
    ///      rule a mailbox removal uses (`mailbox_removal/qualify.sql`):
    ///      people whose only source is the link, and companies whose
    ///      people all qualify. A record someone edited, noted, listed,
    ///      favorited, set a reminder on or referenced is kept, and so are
    ///      the people of a company kept for that reason. Archived
    ///      companies and companies with `email_sync = false` are kept so
    ///      the team's explicit "off" choice survives the link teardown.
    ///   2. Delete those people, then those companies. `crm_domains`
    ///      falls out via FK cascade.
    ///   3. Delete the link's remaining `crm_contact_sources` rows under
    ///      `team_id`: the records kept in step 1 lose the link's source.
    ///
    /// Scoping every query to `team_id` keeps the blast radius bounded
    /// — sources the link contributed to a *different* team (from a
    /// prior membership) are untouched.
    ///
    /// Does NOT take per-`(team, domain)` advisory locks. A link can
    /// span many domains within a team, and a concurrent populate on
    /// the same team won't see the user as a member once the team
    /// membership change has propagated, so the race window is benign.
    ///
    /// Used by the `DepopulateCrmForUser` backfill step (fired when a
    /// user is removed from a team) and by mailbox deletion.
    fn depopulate_link_in_team(
        &self,
        team_id: &uuid::Uuid,
        link_id: &uuid::Uuid,
    ) -> impl Future<Output = Result<(), CrmError>> + Send;

    /// Returns the team id that `macro_id` belongs to. When the user is on
    /// multiple teams the highest-privileged role wins (Postgres orders the
    /// `team_role` enum as `member < admin < owner`), matching the
    /// behavior of `entity_access_core::ports::get_user_team`. Returns
    /// `Ok(None)` when the user has no team membership.
    fn get_team_id_for_user(
        &self,
        macro_id: &str,
    ) -> impl Future<Output = Result<Option<uuid::Uuid>, CrmError>> + Send;

    /// Revokes any enrolled promoted shared inbox in `team_id` that no longer
    /// has a connected team delegate (`macro_user_links` + `team_user`) and
    /// returns every `(link_id, token)` queued in `crm_email_teardown_queue`
    /// (including promoted former-secondary member links) for fenced teardown.
    fn revoke_orphaned_shared_inboxes_in_team(
        &self,
        _team_id: &uuid::Uuid,
    ) -> impl Future<Output = Result<Vec<(uuid::Uuid, i64)>, CrmError>> + Send {
        async { Ok(Vec::new()) }
    }

    /// Guarded orphan-teardown entry point: verifies under `email_links FOR NO KEY UPDATE`
    /// that `(team_id, link_id)` still matches `token` in `crm_email_teardown_queue`
    /// and has no active consent before deleting CRM records/sources, clearing
    /// `WHERE token = $3` atomically on completion. Stale tokens no-op.
    fn depopulate_orphaned_link_in_team(
        &self,
        team_id: &uuid::Uuid,
        link_id: &uuid::Uuid,
        _token: i64,
    ) -> impl Future<Output = Result<(), CrmError>> + Send {
        self.depopulate_link_in_team(team_id, link_id)
    }

    /// Guarded departed-member teardown entry point: tears down inactive CRM
    /// sources from a departed member's owned link while leaving any link that
    /// was re-enrolled after the member rejoined intact.
    fn depopulate_departed_member_link_in_team(
        &self,
        team_id: &uuid::Uuid,
        _departed_user_id: &str,
        link_id: &uuid::Uuid,
    ) -> impl Future<Output = Result<(), CrmError>> + Send {
        self.depopulate_link_in_team(team_id, link_id)
    }

    /// Legacy company exclusion switch, restricted to companies visible to
    /// `actor`. False blocks email ingestion and CRM email access for all
    /// company domains, preserving company/contact rows. True clears exact team
    /// exclusions and schedules consenting mailboxes for backfill. Personal and
    /// broader parent-domain blocks still apply. Hidden companies must be
    /// unhidden first. Privacy changes and ingestion serialize through the same
    /// transaction lock. Refuse exclusions covering a team member's primary
    /// connected mailbox domain.
    fn set_email_sync_for_viewer(
        &self,
        team_id: &uuid::Uuid,
        company_id: &uuid::Uuid,
        email_sync: bool,
        actor: Option<&str>,
    ) -> impl Future<Output = Result<(), CrmError>> + Send;

    /// Toggle `crm_companies.hidden` for `(company_id, team_id)` when visible
    /// to `actor`. The company's visible contacts cascade with the flag — hide
    /// soft-hides visible `crm_contacts` rows (`hidden = TRUE`) and un-hide
    /// restores them (`hidden = FALSE`). Contact data and `crm_contact_sources`
    /// are preserved across the cycle, so un-hide is a true reverse of hide.
    /// The cascade overwrites individual contact-hide state set via
    /// [`set_contact_hidden_for_viewer`]; un-hide blanket-resets visible
    /// contacts to visible regardless of how each one got hidden.
    ///
    /// Unmarked archives still disable email until the follow-up activation.
    /// Archive retries and unhide preserve a marked archive's sync state;
    /// older archives resume sync unless a domain or parent is explicitly blocked. Only
    /// archive-derived blocks are removed. Consent-aware history is scheduled
    /// in the same transaction when eligibility returns.
    ///
    /// Both branches hold the same per-`(team, domain)` advisory locks
    /// [`populate_contact`] takes so a populate-vs-hide race can't
    /// observe a stale `hidden` value mid-cascade — without the lock,
    /// a populate could read `hidden = false` then write a visible
    /// contact under a company that's about to commit `hidden = true`.
    ///
    /// Returns [`CrmError::CompanyNotFoundForTeam`] on a non-matching or
    /// invisible pair.
    ///
    /// [`populate_contact`]: CompaniesRepository::populate_contact
    /// [`set_contact_hidden_for_viewer`]: CompaniesRepository::set_contact_hidden_for_viewer
    /// Un-hide also copies uncopied legacy deal values into a shared pipeline
    /// in that same transaction; a failed copy leaves the company archived.
    ///
    /// Returns the people the change reaches.
    fn set_company_hidden_for_viewer(
        &self,
        team_id: &uuid::Uuid,
        company_id: &uuid::Uuid,
        hidden: bool,
        actor: Option<&str>,
    ) -> impl Future<Output = Result<CompanyHiddenPeople, CrmError>> + Send;

    /// Set the team-scoped display-name override
    /// (`crm_companies.custom_name`) for `(company_id, team_id)` when visible
    /// to `actor`. Read paths COALESCE the override over the global
    /// `crm_domain_directory` name, so the new name takes effect on every
    /// listing/search immediately; the directory itself is never touched (it is
    /// global across teams). `include_hidden` mirrors the other write paths:
    /// `false` (member) callers can't reach hidden companies. Returns
    /// [`CrmError::CompanyNotFoundForTeam`] when the company doesn't exist,
    /// belongs to another team, or is hidden or private from the caller.
    fn set_company_custom_name_for_viewer(
        &self,
        team_id: &uuid::Uuid,
        company_id: &uuid::Uuid,
        name: &str,
        include_hidden: bool,
        actor: Option<&str>,
    ) -> impl Future<Output = Result<(), CrmError>> + Send;

    /// Replace the team's logo override only while the actor still has CRM access.
    /// Hidden records additionally require both `include_hidden` and a current
    /// admin/owner membership. Recheck these facts atomically with the write.
    /// `None` restores the automatic primary-domain logo.
    fn set_company_custom_logo(
        &self,
        team_id: &uuid::Uuid,
        company_id: &uuid::Uuid,
        file_id: Option<uuid::Uuid>,
        actor: &str,
        include_hidden: bool,
    ) -> impl Future<Output = Result<(), CrmError>> + Send;

    /// Toggle `crm_contacts.hidden` for `contact_id`, scoped to `team_id` and
    /// contacts (and parents) visible to `actor`. Returns
    /// [`CrmError::ContactNotFoundForTeam`] when the contact does not exist,
    /// belongs to another team, or is invisible to `actor`.
    fn set_contact_hidden_for_viewer(
        &self,
        team_id: &uuid::Uuid,
        contact_id: &uuid::Uuid,
        hidden: bool,
        actor: Option<&str>,
    ) -> impl Future<Output = Result<(), CrmError>> + Send;

    /// Set `crm_contacts.name` for `contact_id`, scoped to `team_id` and
    /// contacts (and parents) visible to `actor`. Unlike company names there is
    /// no global directory involved — `name` is already a team-scoped column —
    /// so this is a plain overwrite. `include_hidden` mirrors the read paths
    /// ([`get_contact_for_team_for_viewer`]): `false` (member) callers can't
    /// reach a hidden contact or a contact under a hidden company. Returns
    /// [`CrmError::ContactNotFoundForTeam`] when the contact doesn't exist,
    /// belongs to another team, or is hidden or private from the caller. A
    /// renamed contact is marked `manually_created`, as every other edit marks
    /// it: someone worked on it, so removing a mailbox's records keeps it.
    ///
    /// [`get_contact_for_team_for_viewer`]: CompaniesRepository::get_contact_for_team_for_viewer
    fn set_contact_name_for_viewer(
        &self,
        team_id: &uuid::Uuid,
        contact_id: &uuid::Uuid,
        name: &str,
        include_hidden: bool,
        actor: Option<&str>,
    ) -> impl Future<Output = Result<(), CrmError>> + Send;

    /// Set (`Some`) or clear (`None`) the contact's LinkedIn profile, already
    /// normalized, with [`Self::set_contact_name_for_viewer`]'s scope, hidden
    /// and private visibility guard, and `manually_created` mark. Returns
    /// [`CrmError::ContactNotFoundForTeam`] when the contact doesn't exist,
    /// belongs to another team, or is hidden or private from the caller.
    fn set_contact_linkedin_for_viewer(
        &self,
        team_id: &uuid::Uuid,
        contact_id: &uuid::Uuid,
        linkedin_url: Option<&str>,
        include_hidden: bool,
        actor: Option<&str>,
    ) -> impl Future<Output = Result<(), CrmError>> + Send;

    /// Set (`Some`) or clear (`None`) the contact's role, already normalized,
    /// with [`Self::set_contact_linkedin_for_viewer`]'s scope, hidden and
    /// private visibility guard, and `manually_created` mark.
    fn set_contact_role_for_viewer(
        &self,
        team_id: &uuid::Uuid,
        contact_id: &uuid::Uuid,
        role: Option<&str>,
        include_hidden: bool,
        actor: Option<&str>,
    ) -> impl Future<Output = Result<(), CrmError>> + Send;

    /// Add, remove or choose the primary of a contact's addresses, link or
    /// switch a personal-provider contact's company, or unlink a company,
    /// enforcing private ownership and private domain and address reservations
    /// for `actor`. Validate the domain command against the locked current
    /// record. Preserve history, sources and visibility; protect manually
    /// edited records from sync orphan cleanup. Reject same-team email
    /// conflicts and inaccessible destination companies. Serialize with company
    /// visibility and email sync. Moving a Team person under `actor`'s private
    /// company makes them private, so it needs `may_change_visibility` (see
    /// [`crate::record_visibility::authoring_actor`]) and a person eligible
    /// to be made private; moving them out from under it, to a Team company or
    /// none, shares them again, so it needs `may_change_visibility` too.
    fn update_contact_for_viewer(
        &self,
        team_id: &uuid::Uuid,
        contact_id: &uuid::Uuid,
        update: &super::contact_update::ContactFieldUpdate,
        include_hidden: bool,
        actor: Option<&str>,
        may_change_visibility: bool,
    ) -> impl Future<Output = Result<CrmContact, CrmError>> + Send;

    /// Add or remove one of a company's domains, as
    /// [`super::company_domains::CompanyDomainUpdate::resolve`] decides against
    /// the company read under the edit's locks. Takes the exclusive team privacy
    /// lock, checks a domain added to a company whose sync is off against
    /// members' connected mailboxes, then takes the domain's lock and the
    /// company row. An added domain is dated after every domain the company
    /// holds, so its primary domain and name stay. Marks the company manually
    /// created so sync orphan cleanup keeps the team's edit, records a matching
    /// change for selected contribution rules, and schedules contribution
    /// history when a removal lets the domain's mail sync again. Never deletes
    /// contacts or mail and never writes the domain directory. Returns the
    /// company as [`Self::get_company_for_team_for_viewer`] reads it, without contacts.
    fn update_company_domains(
        &self,
        team_id: &uuid::Uuid,
        company_id: &uuid::Uuid,
        update: &super::company_domains::CompanyDomainUpdate,
        editor: super::company_domains::CompanyDomainEditor,
        actor: Option<&str>,
    ) -> impl Future<Output = Result<CrmCompanyWithContacts, CrmError>> + Send;

    /// Batched authorization probe for a CRM-scoped email query, filtered to
    /// records visible to `actor` so another member's private companies and
    /// contacts evaluate as absent. Returns per-input status the email service
    /// maps into typed `EmailErr` variants (`CrmDomainNotFound`,
    /// `CrmDomainNotPermitted`, `CrmAddressNotFound`, `CrmAddressNotPermitted`,
    /// `CrmDisabledForTeam`).
    ///
    /// `domains` and `addresses` are expected to be lowercased by the caller.
    /// Either may be empty; both may be non-empty but the service-layer caller
    /// enforces mutual exclusivity.
    ///
    /// Read-only and not transactional. The dynamic email query independently
    /// checks mailbox consent and thread exclusions against current state.
    fn crm_scope_precheck_for_viewer(
        &self,
        team_id: &uuid::Uuid,
        domains: &[String],
        addresses: &[String],
        actor: Option<&str>,
    ) -> impl Future<Output = Result<CrmScopePrecheck, CrmError>> + Send;

    /// Lists a team's CRM companies visible to `actor` (`None` restricts to
    /// Team-visible companies only) for the soup feed, hydrated with domains
    /// and primary-domain directory metadata. Record visibility is independent
    /// of email consent. `hidden` selects active rows (`VisibleOnly`), archived
    /// rows (`HiddenOnly`), or both on explicit-ID reads (`IncludeHidden`;
    /// browse queries with empty `company_ids` still return active rows only).
    /// The caller is responsible for enforcing admin/owner role before reaching
    /// this method. Empty `company_ids` = all rows matching the `hidden`
    /// filter; non-empty = whitelist. `search` keeps the companies whose shown
    /// name or any domain contains it, case-insensitively, in the same sort and
    /// paging. `cursor` seeks strictly past the previous soup page's last row
    /// (`None` = first page). All sort orders tiebreak on `id DESC`.
    ///
    /// `user_id` scopes the per-user `UserHistory` join used by the `Viewed*`
    /// sort variants. Pass the requesting user's id verbatim (as stored in
    /// `team_user.user_id` / `UserHistory."userId"`); internal callers without
    /// a user can pass an empty string — `Viewed*` sorts then collapse to NULL
    /// (no viewed-at signal).
    #[expect(
        clippy::too_many_arguments,
        reason = "Soup company listing takes viewer history user, visibility actor, exact IDs, archive filter, search, sort, cursor, and page limit"
    )]
    fn list_companies_for_soup_for_viewer(
        &self,
        team_id: &uuid::Uuid,
        user_id: &str,
        actor: Option<&str>,
        company_ids: &[uuid::Uuid],
        hidden: CrmCompanyHiddenFilter,
        search: Option<&str>,
        sort: CrmCompanyListSort,
        cursor: Option<CrmCompanySoupCursor>,
        limit: i64,
    ) -> impl Future<Output = Result<Vec<CrmCompanyForSoup>, CrmError>> + Send;

    /// Lists the contacts of `company_id` visible to `actor`, scoped to
    /// `team_id` via the contact's company. Returns
    /// [`CrmError::CompanyNotFoundForTeam`] when the company doesn't exist,
    /// isn't owned by the team, is invisible to `actor`, or — for non-admin
    /// viewers (`include_hidden = false`) — is hidden. With `include_hidden =
    /// false` hidden contacts are filtered out and hidden parent companies 404;
    /// with `include_hidden = true` (admin/owner) every visible contact is
    /// returned and hidden parent companies are reachable. Ordered
    /// alphabetically (case-insensitive) by display name, falling back to email
    /// when the contact has no name; ties break on `id DESC`.
    fn list_contacts_for_company_for_viewer(
        &self,
        team_id: &uuid::Uuid,
        company_id: &uuid::Uuid,
        include_hidden: bool,
        actor: Option<&str>,
    ) -> impl Future<Output = Result<Vec<CrmContact>, CrmError>> + Send;

    /// One page of `company_id`'s Team list, in
    /// [`Self::list_contacts_for_company_for_viewer`]'s order, holding the
    /// contacts visible to `actor` that `query` selects. Company and contact
    /// visibility follow `include_hidden` and `actor` as there; under an
    /// archived company every contact counts as archived. Returns
    /// [`CrmError::CompanyNotFoundForTeam`] when the company isn't visible.
    fn list_company_contacts_page_for_viewer(
        &self,
        team_id: &uuid::Uuid,
        company_id: &uuid::Uuid,
        include_hidden: bool,
        actor: Option<&str>,
        query: &CrmCompanyContactsQuery,
    ) -> impl Future<Output = Result<CrmCompanyContactsPage, CrmError>> + Send;

    /// Fetches a single CRM contact by id visible to `actor`, scoped to
    /// `team_id`. Returns `Ok(None)` when the contact doesn't exist, belongs to
    /// a different team, is invisible to `actor` (including via a private
    /// parent company), or — for non-admin viewers (`include_hidden = false`) —
    /// the contact or its parent company is hidden. With `include_hidden =
    /// true` (admin/owner) archived visible contacts are reachable. The handler
    /// converts `None` into a 404 [`CrmError::ContactNotFoundForTeam`].
    fn get_contact_for_team_for_viewer(
        &self,
        team_id: &uuid::Uuid,
        contact_id: &uuid::Uuid,
        include_hidden: bool,
        actor: Option<&str>,
    ) -> impl Future<Output = Result<Option<CrmContact>, CrmError>> + Send;

    /// [`Self::get_contact_for_team_for_viewer`] with the contact's company
    /// summary, in one statement. The summary's name and domain resolve as
    /// [`Self::get_company_for_team_for_viewer`] resolves them; it is `None`
    /// when the contact has no company. Visibility is the contact read's: a
    /// member never reaches a contact under a hidden company, and private
    /// contacts or private parents require their owner's `actor`.
    fn get_contact_detail_for_team_for_viewer(
        &self,
        team_id: &uuid::Uuid,
        contact_id: &uuid::Uuid,
        include_hidden: bool,
        actor: Option<&str>,
    ) -> impl Future<Output = Result<Option<CrmContactDetail>, CrmError>> + Send;

    /// Searches the team's contacts visible to `actor` whose email or name
    /// contains `query` (case-insensitive), most recently interacted first, at
    /// most `limit` rows. An empty query lists the most recent visible
    /// contacts. Hidden contacts and contacts under hidden companies are
    /// excluded unless `include_hidden` (admin/owner).
    fn search_contacts_for_team_for_viewer(
        &self,
        team_id: &uuid::Uuid,
        query: &str,
        limit: i64,
        include_hidden: bool,
        actor: Option<&str>,
    ) -> impl Future<Output = Result<Vec<CrmContact>, CrmError>> + Send;

    /// The team's other contacts visible to `actor` that hold one of
    /// `contact_id`'s addresses, primary or further, most recently interacted
    /// first, at most `limit` rows. Hidden contacts and contacts under hidden
    /// companies are excluded, as merge pickers list neither.
    fn list_contacts_sharing_addresses_for_viewer(
        &self,
        team_id: &uuid::Uuid,
        contact_id: &uuid::Uuid,
        limit: i64,
        actor: Option<&str>,
    ) -> impl Future<Output = Result<Vec<SharedAddressContact>, CrmError>> + Send;

    /// Fetches a single CRM contact by email, scoped to `team_id` via the
    /// contact's company. Email matching is case-insensitive. Returns
    /// `Ok(None)` when the contact doesn't exist, belongs to a different
    /// team, or — for non-admin viewers (`include_hidden = false`) — the
    /// contact or its parent company is hidden. With `include_hidden = true`
    /// (admin/owner), archives are reachable. Private contacts and private
    /// parents require their owner's `actor`, regardless of archive privileges.
    /// Returns [`CrmError::InvalidRequest`] if multiple visible contacts match;
    /// callers must select an explicit contact ID rather than guess a company.
    fn get_contact_by_email_for_team(
        &self,
        team_id: &uuid::Uuid,
        email: &str,
        include_hidden: bool,
        actor: Option<&str>,
    ) -> impl Future<Output = Result<Option<CrmContact>, CrmError>> + Send;

    /// Fetches a single CRM company by id visible to `actor`, scoped to
    /// `team_id`, hydrated with all domains (ordered by `created_at ASC` —
    /// primary first), the primary domain's `crm_domain_directory` display
    /// metadata (name + description), and, when `include_contacts`, the
    /// company's visible contact list (subject to `include_hidden` and `actor`;
    /// empty otherwise). Returns `Ok(None)` when the company doesn't exist,
    /// belongs to a different team, is invisible to `actor`, or — for non-admin
    /// viewers (`include_hidden = false`) — the company is hidden. With
    /// `include_hidden = true` (admin/owner) archived visible companies are
    /// reachable. The handler converts `None` into a 404
    /// [`CrmError::CompanyNotFoundForTeam`].
    fn get_company_for_team_for_viewer(
        &self,
        team_id: &uuid::Uuid,
        company_id: &uuid::Uuid,
        include_hidden: bool,
        include_contacts: bool,
        actor: Option<&str>,
    ) -> impl Future<Output = Result<Option<CrmCompanyWithContacts>, CrmError>> + Send;

    /// The team's company for `domain` (lowercase), read like
    /// [`Self::get_company_for_team_for_viewer`] without its contacts. `Ok(None)` when
    /// the team tracks no company at the domain, or when that company is
    /// hidden and `include_hidden` is false.
    /// Private companies require their owner's `actor`, including for admins.
    fn get_company_by_domain_for_team(
        &self,
        team_id: &uuid::Uuid,
        domain: &str,
        include_hidden: bool,
        actor: Option<&str>,
    ) -> impl Future<Output = Result<Option<CrmCompanyWithContacts>, CrmError>> + Send;

    /// Resolve lowercased `domains` to visible, non-archived company IDs in
    /// `team_id`. Private companies match only when `actor` owns them,
    /// regardless of team role.
    fn find_visible_company_ids_by_domains(
        &self,
        team_id: &uuid::Uuid,
        domains: &[String],
        actor: Option<&str>,
    ) -> impl Future<Output = Result<std::collections::HashMap<String, uuid::Uuid>, CrmError>> + Send;

    /// Read the team's CRM configuration from `team_crm_settings`.
    /// A missing row yields [`CrmTeamSettings::default`].
    fn get_team_settings(
        &self,
        team_id: &uuid::Uuid,
    ) -> impl Future<Output = Result<CrmTeamSettings, CrmError>> + Send;

    /// Field-wise partial upsert of the team's CRM configuration.
    /// Unprovided fields keep their current values (or column defaults
    /// on insert); `team_views` is replaced whole. Never touches
    /// `crm_enabled`. Returns the resulting row.
    fn update_team_settings(
        &self,
        team_id: &uuid::Uuid,
        patch: &CrmTeamSettingsPatch,
    ) -> impl Future<Output = Result<CrmTeamSettings, CrmError>> + Send;
}
