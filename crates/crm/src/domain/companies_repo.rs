//! Port for persistence operations on CRM companies.

use crate::domain::import_requests::{ImportMark, ImportReceipt, ImportRecordKind, ImportRequest};
use crate::domain::model::{
    CrmBlockedDomain, CrmCompanyContactsPage, CrmCompanyContactsQuery, CrmCompanyForSoup,
    CrmCompanyWithContacts, CrmContact, CrmContactDetail, CrmError, CrmScopePrecheck,
    CrmTeamSettings, CrmTeamSettingsPatch, DepopulateContactOutcome, DomainMetadata,
};
use chrono::{DateTime, Utc};

/// Sort order for [`CompaniesRepository::list_companies_for_soup`]. All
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

/// Keyset cursor for [`CompaniesRepository::list_companies_for_soup`].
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

/// A manual company name override, with the previous team-owned name.
#[cfg(feature = "outbound")]
pub(crate) struct CompanyRenamed {
    pub(crate) id: String,
    pub(crate) change: activity::domain::models::NameChange,
}

#[cfg(feature = "outbound")]
impl activity::DomainActivity for CompanyRenamed {
    const ENTITY_TYPE: activity::EntityType = activity::EntityType::CrmCompany;

    fn entity_id(&self) -> &str {
        &self.id
    }

    fn into_action(self) -> activity::Action {
        activity::Action::Renamed(self.change)
    }
}

/// A manual contact name change.
#[cfg(feature = "outbound")]
pub(crate) struct ContactRenamed {
    pub(crate) id: String,
    pub(crate) change: activity::domain::models::NameChange,
}

#[cfg(feature = "outbound")]
impl activity::DomainActivity for ContactRenamed {
    const ENTITY_TYPE: activity::EntityType = activity::EntityType::CrmContact;

    fn entity_id(&self) -> &str {
        &self.id
    }

    fn into_action(self) -> activity::Action {
        activity::Action::Renamed(self.change)
    }
}

/// Inputs shared by manual company and contact creation, including request replay.
pub struct CrmCreationContext {
    /// Timestamp used to seed the record's interactions and creation activity.
    pub now: DateTime<Utc>,
    /// Record ID to reuse on a replay, when supplied.
    pub id: Option<uuid::Uuid>,
    /// Actor responsible for the creation activity.
    pub attribution: activity::Attribution,
    /// Import receipt to stamp in the creation transaction, when present.
    pub import: Option<ImportMark>,
}

/// Persistence operations for CRM companies and their associated domains.
pub trait CompaniesRepository:
    super::email_privacy::EmailPrivacyRepository + super::auth::CrmMemberAccess
{
    /// Current membership and effective CRM access, without a permission cache.
    fn current_member_access(
        &self,
        user_id: &str,
    ) -> impl Future<Output = Result<Option<(uuid::Uuid, bool)>, CrmError>> + Send;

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
    /// each as [`Self::get_company_for_team`] titles it after the access
    /// check: the viewer has current membership and effective CRM access on
    /// the company's team, and a hidden company
    /// is visible only to that team's admins and owners. Others are left out.
    fn preview_companies(
        &self,
        viewer_id: &str,
        company_ids: &[uuid::Uuid],
    ) -> impl Future<Output = Result<Vec<super::previews::CrmCompanyPreview>, CrmError>> + Send;

    /// Previews of the contacts in `contact_ids` that `viewer_id` may open,
    /// with [`Self::get_contact_for_team`]'s visibility after the access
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
        entity_types: &[models_properties::EntityType],
    ) -> impl Future<Output = Result<Vec<super::association::CrmActivityEdge>, CrmError>> + Send;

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
    #[expect(
        clippy::too_many_arguments,
        reason = "mirrors populate_contact's inputs"
    )]
    fn populate_unfiled_contact(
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
            CrmCreationContext {
                now,
                id: None,
                attribution: activity::Attribution::direct(activity::Actor::new_from_bot(
                    bot_id::MACRO_SYSTEM_BOT_ID,
                )),
                import: None,
            },
        )
    }

    /// Create a manual record, reusing the same ID on replay when supplied.
    /// `context.import` stamps an import request's receipt in the same transaction.
    fn create_contact_for_team_with_id(
        &self,
        team_id: &uuid::Uuid,
        email: Option<&str>,
        name: &str,
        context: CrmCreationContext,
    ) -> impl Future<Output = Result<CrmContact, CrmError>> + Send;

    /// [`Self::create_contact_for_team`] for an address on a company domain:
    /// files the contact under the team's company for the address's domain,
    /// creating that company as [`Self::populate_contact`] does when the team
    /// has none (no name of its own, not `manually_created`, interactions
    /// seeded from `now`). The contact stays without a company when the team
    /// blocks the domain or its company is hidden. Returns
    /// [`CrmError::ContactAlreadyExistsForCompany`] when that company, or a
    /// contact without a company, already has the address. Records no mailbox
    /// source and reads no mail. The caller rules out personal and generic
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
            CrmCreationContext {
                now,
                id: None,
                attribution: activity::Attribution::direct(activity::Actor::new_from_bot(
                    bot_id::MACRO_SYSTEM_BOT_ID,
                )),
                import: None,
            },
        )
    }

    /// Create a manual record, reusing the same ID on replay when supplied.
    /// `context.import` stamps an import request's receipt in the same transaction.
    fn create_contact_for_email_domain_with_id(
        &self,
        team_id: &uuid::Uuid,
        email: &str,
        name: &str,
        context: CrmCreationContext,
    ) -> impl Future<Output = Result<CrmContact, CrmError>> + Send;

    /// The domains `team_id` keeps out of email sync, alphabetically.
    fn list_blocked_domains(
        &self,
        team_id: &uuid::Uuid,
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

    /// Removes a team contribution exclusion and schedules consenting members
    /// for backfill. Does not restore archived records. Idempotent.
    fn unblock_domain(
        &self,
        team_id: &uuid::Uuid,
        domain: &str,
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
    /// [`Self::get_company_for_team`].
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
            CrmCreationContext {
                now,
                id: None,
                attribution: activity::Attribution::direct(activity::Actor::new_from_bot(
                    bot_id::MACRO_SYSTEM_BOT_ID,
                )),
                import: None,
            },
        )
    }

    /// Create a manual record, reusing the same ID on replay when supplied.
    /// `context.import` stamps an import request's receipt in the same transaction.
    fn create_company_for_team_with_id(
        &self,
        team_id: &uuid::Uuid,
        domain: Option<&str>,
        name: &str,
        context: CrmCreationContext,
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
            team_id,
            company_id,
            email,
            name,
            include_hidden,
            CrmCreationContext {
                now,
                id: None,
                attribution: activity::Attribution::direct(activity::Actor::new_from_bot(
                    bot_id::MACRO_SYSTEM_BOT_ID,
                )),
                import: None,
            },
        )
    }

    /// Create a manual record, reusing the same ID on replay when supplied.
    /// `context.import` stamps an import request's receipt in the same transaction.
    fn create_contact_for_company_with_id(
        &self,
        team_id: &uuid::Uuid,
        company_id: &uuid::Uuid,
        email: Option<&str>,
        name: &str,
        include_hidden: bool,
        context: CrmCreationContext,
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

    /// The company or contact `record_id` of `team_id` is now: itself while
    /// it is live, else the survivor it was merged into; `None` once deleted.
    fn import_record_now(
        &self,
        team_id: &uuid::Uuid,
        kind: ImportRecordKind,
        record_id: &uuid::Uuid,
    ) -> impl Future<Output = Result<Option<uuid::Uuid>, CrmError>> + Send;

    /// Read the cached [`DomainMetadata`] for `domain` from
    /// `crm_domain_directory`, if any. `domain` is matched
    /// case-insensitively. Returns `Ok(None)` when no row exists for
    /// the domain — the caller is expected to resolve via
    /// [`crate::domain::company_metadata_resolver::CompanyMetadataResolver`]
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
    /// matching `crm_contact_sources` row, then `crm_contacts` if no other
    /// source rows remain for that contact, then `crm_companies` (cascading
    /// to `crm_domains`) if no other contact rows remain for that company
    /// **and** the company has `email_sync = true`. Companies with
    /// `email_sync = false` are kept because that flag is an explicit
    /// team-side opt-out (the team turned off email sharing for this
    /// company) — preserving the row makes the choice survive a link
    /// teardown so a future populate doesn't re-discover the company
    /// in a "default sync = true" state.
    ///
    /// Source and contact rows are derived data and are always cleaned
    /// up regardless of the company's `email_sync` — except rows with
    /// `manually_created = TRUE` (user-created via
    /// [`create_contact_for_company`] / [`create_company_for_team`]),
    /// which are never deleted by this teardown.
    ///
    /// [`create_contact_for_company`]: CompaniesRepository::create_contact_for_company
    /// [`create_company_for_team`]: CompaniesRepository::create_company_for_team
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

    /// Bulk counterpart to [`depopulate_contact`]: removes everything
    /// the link contributed to a single team's CRM rows. In one
    /// transaction:
    ///   1. Delete every `crm_contact_sources` row whose `link_id`
    ///      matches AND whose contact lives under `team_id`.
    ///   2. Delete every `crm_contacts` row in `team_id` that has no
    ///      remaining `crm_contact_sources` (orphaned by step 1 or by
    ///      any earlier cleanup race).
    ///   3. Delete every `crm_companies` row in `team_id` that has no
    ///      remaining `crm_contacts` AND `email_sync = true`. Companies
    ///      with `email_sync = false` are preserved so the team's
    ///      explicit "off" choice survives the link teardown.
    ///      `crm_domains` falls out via FK cascade.
    ///
    /// Scoping every query to `team_id` keeps the blast radius bounded
    /// — sources the link contributed to a *different* team (from a
    /// prior membership) are untouched — and lets the orphan cleanup
    /// run as a single SQL pass per layer instead of snapshotting
    /// candidate ids into memory first.
    ///
    /// Does NOT take per-`(team, domain)` advisory locks. A link can
    /// span many domains within a team, and a concurrent populate on
    /// the same team won't see the user as a member once the team
    /// membership change has propagated, so the race window is benign.
    ///
    /// Used by the `DepopulateCrmForUser` backfill step (fired when a
    /// user is removed from a team).
    fn depopulate_link_in_team(
        &self,
        team_id: &uuid::Uuid,
        link_id: &uuid::Uuid,
    ) -> impl Future<Output = Result<(), CrmError>> + Send;

    /// Returns the team id that `macro_id` belongs to. When the user is on
    /// multiple teams the highest-privileged role wins (Postgres orders the
    /// `team_role` enum as `member < admin < owner`), matching the
    /// behavior of `entity_access::ports::get_user_team`. Returns
    /// `Ok(None)` when the user has no team membership.
    fn get_team_id_for_user(
        &self,
        macro_id: &str,
    ) -> impl Future<Output = Result<Option<uuid::Uuid>, CrmError>> + Send;

    /// Legacy company exclusion switch. False blocks email ingestion and CRM
    /// email access for all company domains, preserving company/contact rows.
    /// True clears exact team exclusions and schedules consenting mailboxes
    /// for backfill. Personal and broader parent-domain blocks still apply.
    /// Hidden companies must be unhidden first. Privacy changes and ingestion
    /// serialize through the same transaction lock. Refuse exclusions covering
    /// a team member's primary connected mailbox domain.
    fn set_email_sync(
        &self,
        team_id: &uuid::Uuid,
        company_id: &uuid::Uuid,
        email_sync: bool,
        attribution: activity::Attribution,
    ) -> impl Future<Output = Result<(), CrmError>> + Send;

    /// Toggle `crm_companies.hidden` for `(company_id, team_id)`. The
    /// company's contacts cascade with the flag — hide soft-hides every
    /// `crm_contacts` row (`hidden = TRUE`) and un-hide restores them
    /// (`hidden = FALSE`). Contact data and `crm_contact_sources` are
    /// preserved across the cycle, so un-hide is a true reverse of
    /// hide. The cascade overwrites individual contact-hide state set
    /// via [`set_contact_hidden`]; un-hide blanket-resets contacts to
    /// visible regardless of how each one got hidden.
    ///
    /// Hide additionally forces `email_sync = false`, blocking ingestion and
    /// team email access. Unhide leaves that exclusion in place until an admin
    /// explicitly removes it with [`set_email_sync`]. Refuse hiding when that
    /// exclusion covers a team member's primary connected mailbox domain.
    ///
    /// Both branches hold the same per-`(team, domain)` advisory locks
    /// [`populate_contact`] takes so a populate-vs-hide race can't
    /// observe a stale `hidden` value mid-cascade — without the lock,
    /// a populate could read `hidden = false` then write a visible
    /// contact under a company that's about to commit `hidden = true`.
    ///
    /// Returns [`CrmError::CompanyNotFoundForTeam`] on a non-matching
    /// pair.
    ///
    /// [`set_email_sync`]: CompaniesRepository::set_email_sync
    /// [`set_contact_hidden`]: CompaniesRepository::set_contact_hidden
    fn set_company_hidden(
        &self,
        team_id: &uuid::Uuid,
        company_id: &uuid::Uuid,
        hidden: bool,
    ) -> impl Future<Output = Result<(), CrmError>> + Send;

    /// Write the same mutation with verified caller attribution in its transaction.
    fn set_company_hidden_attributed(
        &self,
        team_id: &uuid::Uuid,
        company_id: &uuid::Uuid,
        hidden: bool,
        attribution: activity::Attribution,
    ) -> impl Future<Output = Result<(), CrmError>> + Send;

    /// Set the team-scoped display-name override
    /// (`crm_companies.custom_name`) for `(company_id, team_id)`. Read
    /// paths COALESCE the override over the global
    /// `crm_domain_directory` name, so the new name takes effect on
    /// every listing/search immediately; the directory itself is never
    /// touched (it is global across teams). `include_hidden` mirrors
    /// the other write paths: `false` (member) callers can't reach
    /// hidden companies. Returns
    /// [`CrmError::CompanyNotFoundForTeam`] when the company doesn't
    /// exist, belongs to another team, or is hidden from the caller.
    fn set_company_custom_name(
        &self,
        team_id: &uuid::Uuid,
        company_id: &uuid::Uuid,
        name: &str,
        include_hidden: bool,
    ) -> impl Future<Output = Result<(), CrmError>> + Send;

    /// Write the same mutation with verified caller attribution in its transaction.
    fn set_company_custom_name_attributed(
        &self,
        team_id: &uuid::Uuid,
        company_id: &uuid::Uuid,
        name: &str,
        include_hidden: bool,
        attribution: activity::Attribution,
    ) -> impl Future<Output = Result<(), CrmError>> + Send;

    /// Toggle `crm_contacts.hidden` for `contact_id`, scoped to
    /// `team_id` via the contact's company. Returns
    /// [`CrmError::ContactNotFoundForTeam`] when the contact does not
    /// exist or belongs to another team.
    fn set_contact_hidden(
        &self,
        team_id: &uuid::Uuid,
        contact_id: &uuid::Uuid,
        hidden: bool,
    ) -> impl Future<Output = Result<(), CrmError>> + Send;

    /// Write the same mutation with verified caller attribution in its transaction.
    fn set_contact_hidden_attributed(
        &self,
        team_id: &uuid::Uuid,
        contact_id: &uuid::Uuid,
        hidden: bool,
        attribution: activity::Attribution,
    ) -> impl Future<Output = Result<(), CrmError>> + Send;

    /// Set `crm_contacts.name` for `contact_id`, scoped to `team_id`
    /// via the contact's company. Unlike company names there is no
    /// global directory involved — `name` is already a team-scoped
    /// column — so this is a plain overwrite. `include_hidden` mirrors
    /// the read paths ([`get_contact_for_team`]): `false` (member)
    /// callers can't reach a hidden contact or a contact under a
    /// hidden company. Returns [`CrmError::ContactNotFoundForTeam`]
    /// when the contact doesn't exist, belongs to another team, or is
    /// hidden from the caller.
    ///
    /// [`get_contact_for_team`]: CompaniesRepository::get_contact_for_team
    fn set_contact_name(
        &self,
        team_id: &uuid::Uuid,
        contact_id: &uuid::Uuid,
        name: &str,
        include_hidden: bool,
    ) -> impl Future<Output = Result<(), CrmError>> + Send;

    /// Write the same mutation with verified caller attribution in its transaction.
    fn set_contact_name_attributed(
        &self,
        team_id: &uuid::Uuid,
        contact_id: &uuid::Uuid,
        name: &str,
        include_hidden: bool,
        attribution: activity::Attribution,
    ) -> impl Future<Output = Result<(), CrmError>> + Send;

    /// Add, remove or choose the primary of a contact's addresses, link or
    /// switch a personal-provider contact's company, or unlink a company.
    /// Validate the domain command against the locked current record.
    /// Preserve history, sources and visibility; protect manually edited records
    /// from sync orphan cleanup. Reject same-team email conflicts and inaccessible
    /// destination companies. Serialize with company visibility and email sync.
    fn update_contact(
        &self,
        team_id: &uuid::Uuid,
        contact_id: &uuid::Uuid,
        update: &super::contact_update::ContactFieldUpdate,
        include_hidden: bool,
    ) -> impl Future<Output = Result<CrmContact, CrmError>> + Send;

    /// Write the same mutation with verified caller attribution in its transaction.
    fn update_contact_attributed(
        &self,
        team_id: &uuid::Uuid,
        contact_id: &uuid::Uuid,
        update: &super::contact_update::ContactFieldUpdate,
        include_hidden: bool,
        attribution: activity::Attribution,
    ) -> impl Future<Output = Result<CrmContact, CrmError>> + Send;

    /// Initialize a further address on an imported contact without a second
    /// activity row; retain the normal contact locks, validation, and ownership checks.
    fn add_imported_contact_email(
        &self,
        team_id: &uuid::Uuid,
        contact_id: &uuid::Uuid,
        email: String,
        include_hidden: bool,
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
    /// company as [`Self::get_company_for_team`] reads it, without contacts.
    fn update_company_domains(
        &self,
        team_id: &uuid::Uuid,
        company_id: &uuid::Uuid,
        update: &super::company_domains::CompanyDomainUpdate,
        editor: super::company_domains::CompanyDomainEditor,
    ) -> impl Future<Output = Result<CrmCompanyWithContacts, CrmError>> + Send;

    /// Write the same mutation with verified caller attribution in its transaction.
    fn update_company_domains_attributed(
        &self,
        team_id: &uuid::Uuid,
        company_id: &uuid::Uuid,
        update: &super::company_domains::CompanyDomainUpdate,
        editor: super::company_domains::CompanyDomainEditor,
        attribution: activity::Attribution,
    ) -> impl Future<Output = Result<CrmCompanyWithContacts, CrmError>> + Send;

    /// Batched authorization probe for a CRM-scoped email query. Returns
    /// per-input status the email service maps into typed `EmailErr`
    /// variants (`CrmDomainNotFound`, `CrmDomainNotPermitted`,
    /// `CrmAddressNotFound`, `CrmAddressNotPermitted`,
    /// `CrmDisabledForTeam`).
    ///
    /// `domains` and `addresses` are expected to be lowercased by the
    /// caller. Either may be empty; both may be non-empty but the
    /// service-layer caller enforces mutual exclusivity.
    ///
    /// Read-only and not transactional. The dynamic email query independently
    /// checks mailbox consent and thread exclusions against current state.
    fn crm_scope_precheck(
        &self,
        team_id: &uuid::Uuid,
        domains: &[String],
        addresses: &[String],
    ) -> impl Future<Output = Result<CrmScopePrecheck, CrmError>> + Send;

    /// Lists a team's CRM companies for the soup feed, hydrated with
    /// domains and primary-domain directory metadata. Record visibility is
    /// independent of email consent. `hidden = None` or `Some(false)` returns visible
    /// companies; `Some(true)` returns hidden companies — the caller
    /// is responsible for enforcing admin/owner role before reaching
    /// this method (soup's axum router does this). Empty `company_ids`
    /// = all rows matching the `hidden` filter; non-empty = whitelist.
    /// `search` keeps the companies whose shown name or any domain
    /// contains it, case-insensitively, in the same sort and paging.
    /// `cursor` seeks strictly past the previous soup page's last row
    /// (`None` = first page). All sort orders tiebreak on `id DESC`.
    ///
    /// `user_id` scopes the per-user `UserHistory` join used by the
    /// `Viewed*` sort variants. Pass the requesting user's id verbatim
    /// (as stored in `team_user.user_id` / `UserHistory."userId"`);
    /// internal callers without a user can pass an empty string —
    /// `Viewed*` sorts then collapse to NULL (no viewed-at signal).
    #[allow(clippy::too_many_arguments)]
    fn list_companies_for_soup(
        &self,
        team_id: &uuid::Uuid,
        user_id: &str,
        company_ids: &[uuid::Uuid],
        hidden: Option<bool>,
        search: Option<&str>,
        sort: CrmCompanyListSort,
        cursor: Option<CrmCompanySoupCursor>,
        limit: i64,
    ) -> impl Future<Output = Result<Vec<CrmCompanyForSoup>, CrmError>> + Send;

    /// Lists the contacts of `company_id`, scoped to `team_id` via the
    /// contact's company. Returns
    /// [`CrmError::CompanyNotFoundForTeam`] when the company doesn't
    /// exist, isn't owned by the team, or — for non-admin viewers
    /// (`include_hidden = false`) — is hidden. With `include_hidden =
    /// false` hidden contacts are filtered out and hidden parent
    /// companies 404; with `include_hidden = true` (admin/owner) every
    /// owned contact is returned and hidden parent companies are
    /// reachable. Ordered alphabetically (case-insensitive) by display
    /// name, falling back to email when the contact has no name; ties
    /// break on `id DESC`.
    fn list_contacts_for_company(
        &self,
        team_id: &uuid::Uuid,
        company_id: &uuid::Uuid,
        include_hidden: bool,
    ) -> impl Future<Output = Result<Vec<CrmContact>, CrmError>> + Send;

    /// One page of `company_id`'s Team list, in
    /// [`Self::list_contacts_for_company`]'s order, holding the contacts
    /// `query` selects. Company and contact visibility follow
    /// `include_hidden` as there; under an archived company every contact
    /// counts as archived. Returns [`CrmError::CompanyNotFoundForTeam`]
    /// when the company isn't visible.
    fn list_company_contacts_page(
        &self,
        team_id: &uuid::Uuid,
        company_id: &uuid::Uuid,
        include_hidden: bool,
        query: &CrmCompanyContactsQuery,
    ) -> impl Future<Output = Result<CrmCompanyContactsPage, CrmError>> + Send;

    /// Fetches a single CRM contact by id, scoped to `team_id` via the
    /// contact's company. Returns `Ok(None)` when the contact doesn't
    /// exist, belongs to a different team, or — for non-admin viewers
    /// (`include_hidden = false`) — the contact or its parent company
    /// is hidden. With `include_hidden = true` (admin/owner) every
    /// owned contact is reachable. The handler converts `None` into a
    /// 404 [`CrmError::ContactNotFoundForTeam`].
    fn get_contact_for_team(
        &self,
        team_id: &uuid::Uuid,
        contact_id: &uuid::Uuid,
        include_hidden: bool,
    ) -> impl Future<Output = Result<Option<CrmContact>, CrmError>> + Send;

    /// [`Self::get_contact_for_team`] with the contact's company summary,
    /// in one statement. The summary's name and domain resolve as
    /// [`Self::get_company_for_team`] resolves them; it is `None` when the
    /// contact has no company. Visibility is the contact read's: a member
    /// never reaches a contact under a hidden company.
    fn get_contact_detail_for_team(
        &self,
        team_id: &uuid::Uuid,
        contact_id: &uuid::Uuid,
        include_hidden: bool,
    ) -> impl Future<Output = Result<Option<CrmContactDetail>, CrmError>> + Send;

    /// Searches the team's contacts whose email or name contains `query`
    /// (case-insensitive), most recently interacted first, at most `limit`
    /// rows. An empty query lists the most recent contacts. Hidden contacts
    /// and contacts under hidden companies are excluded unless
    /// `include_hidden` (admin/owner).
    fn search_contacts_for_team(
        &self,
        team_id: &uuid::Uuid,
        query: &str,
        limit: i64,
        include_hidden: bool,
    ) -> impl Future<Output = Result<Vec<CrmContact>, CrmError>> + Send;

    /// Fetches a single CRM contact by email, scoped to `team_id` via the
    /// contact's company. Email matching is case-insensitive. Returns
    /// `Ok(None)` when the contact doesn't exist, belongs to a different
    /// team, or — for non-admin viewers (`include_hidden = false`) — the
    /// contact or its parent company is hidden. With `include_hidden = true`
    /// (admin/owner), every owned contact is reachable.
    /// Returns [`CrmError::InvalidRequest`] if multiple visible contacts match;
    /// callers must select an explicit contact ID rather than guess a company.
    fn get_contact_by_email_for_team(
        &self,
        team_id: &uuid::Uuid,
        email: &str,
        include_hidden: bool,
    ) -> impl Future<Output = Result<Option<CrmContact>, CrmError>> + Send;

    /// Fetches a single CRM company by id, scoped to `team_id`,
    /// hydrated with all domains (ordered by `created_at ASC` —
    /// primary first), the primary domain's `crm_domain_directory`
    /// display metadata (name + description), and, when
    /// `include_contacts`, the company's full contact list (subject to
    /// `include_hidden`; empty otherwise). Returns `Ok(None)`
    /// when the company doesn't exist, belongs to a different team,
    /// or — for non-admin viewers (`include_hidden = false`) — the
    /// company is hidden. With `include_hidden = true` (admin/owner)
    /// every owned company is reachable. The handler converts `None`
    /// into a 404 [`CrmError::CompanyNotFoundForTeam`].
    fn get_company_for_team(
        &self,
        team_id: &uuid::Uuid,
        company_id: &uuid::Uuid,
        include_hidden: bool,
        include_contacts: bool,
    ) -> impl Future<Output = Result<Option<CrmCompanyWithContacts>, CrmError>> + Send;

    /// The team's company for `domain` (lowercase), read like
    /// [`Self::get_company_for_team`] without its contacts. `Ok(None)` when
    /// the team tracks no company at the domain, or when that company is
    /// hidden and `include_hidden` is false.
    fn get_company_by_domain_for_team(
        &self,
        team_id: &uuid::Uuid,
        domain: &str,
        include_hidden: bool,
    ) -> impl Future<Output = Result<Option<CrmCompanyWithContacts>, CrmError>> + Send;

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
