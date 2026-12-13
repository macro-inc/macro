//! The CrmService trait and its default implementation.

#[cfg(test)]
mod test;

mod create_as;
mod email_policy_api;
mod email_policy_preview;
mod email_policy_work;
mod email_privacy;
mod record_visibility;
pub use create_as::{ImportContactParent, NewCompany, NewContact};

use crate::contact_phones::{MAX_CONTACT_PHONES, PhoneSource, parse_contact_phones_with_limit};
use crate::{
    auth::{CrmCompanyReceipt, CrmContactReceipt, CrmTeamReceipt},
    companies_repo::{
        CompaniesRepository, CrmCompanyHiddenFilter, CrmCompanyListSort, CrmCompanySoupCursor,
    },
    company_domains::{CompanyDomainEditor, CompanyDomainUpdate},
    company_metadata_resolver::{CompanyMetadataResolver, DomainResolution},
    generic_email_domains::{is_generic_email_domain, is_personal_email_domain},
    import_requests::{ImportRecordKind, ImportRequest, ImportedRecord},
    model::{
        CrmBlockedDomain, CrmCompanyContactsPage, CrmCompanyContactsQuery, CrmCompanyForSoup,
        CrmCompanyWithContacts, CrmContact, CrmContactDetail, CrmError, CrmScopePrecheck,
        CrmTeamSettings, CrmTeamSettingsPatch, DepopulateContactOutcome, SharedAddressContact,
    },
    record_changes::ChangedRecord,
    record_visibility::RecordVisibility,
};
use chrono::{DateTime, TimeDelta, Utc};
use entity_access_core::models::{EditAccessLevel, MemberTeamRole, ViewAccessLevel};
use phone_number::PhoneNumber;
use subsequence_match::ranking::is_automated_recipient;

/// The CrmService exposes operations over CRM records (companies, their
/// domains and contacts).
pub trait CrmService: super::email_privacy::EmailPrivacyService {
    /// Whether CSV planning should consume phone columns as person fields; an
    /// unreadable rollout is [`CrmError::ContactPhonesAvailabilityUnknown`]. Writes recheck.
    fn phone_numbers_enabled(&self) -> impl Future<Output = Result<bool, CrmError>> + Send;

    /// Replace or clear a person's numbers with the same access as a rename.
    fn set_contact_phones(
        &self,
        access: &CrmContactReceipt<ViewAccessLevel>,
        phones: &[String],
    ) -> impl Future<Output = Result<CrmContact, CrmError>> + Send;

    /// Add a CSV row's numbers without replacing numbers already held by the person.
    fn append_contact_phones(
        &self,
        access: &CrmContactReceipt<ViewAccessLevel>,
        phones: &[String],
    ) -> impl Future<Output = Result<CrmContact, CrmError>> + Send;

    /// Add CSV numbers to visible contacts in the authorized team.
    fn import_contact_phones(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        phones: &[(uuid::Uuid, PhoneNumber)],
    ) -> impl Future<Output = Result<u64, CrmError>> + Send;

    /// Current team, effective CRM access, and monotonic team visibility
    /// revision for the authenticated viewer, used to retire client caches.
    fn current_member_authority(
        &self,
        user_id: &str,
    ) -> impl Future<Output = Result<Option<super::companies_repo::CrmMemberAuthority>, CrmError>> + Send;

    /// Current team and effective CRM access for the authenticated viewer.
    /// Used to retire client caches when a membership changes.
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

    /// List the viewer's accessible contacts, collapsed by normalized email.
    /// Team-scoped bot receipts remain restricted to their authorized team.
    fn list_contacts_for_soup(
        &self,
        user_id: &str,
        access: Option<&CrmTeamReceipt<MemberTeamRole>>,
        query: super::contact_listing::CrmContactListQuery,
    ) -> impl Future<Output = Result<Vec<super::contact_listing::CrmContactForSoup>, CrmError>> + Send;

    /// Authorize `record` for the viewer and resolve the records whose
    /// properties and references make an item associated with it: a company
    /// with every contact the viewer may see, or a single contact. Scoped
    /// like [`Self::list_contacts_for_soup`]; a record the viewer cannot see
    /// is reported as not found. Activity resolves all visible records across
    /// CRM-enabled teams without hidden rows or contact-email deduplication;
    /// team-scoped bot receipts limit it to their verified team.
    fn resolve_association(
        &self,
        user_id: &str,
        access: Option<&CrmTeamReceipt<MemberTeamRole>>,
        record: super::association::CrmAssociation,
    ) -> impl Future<Output = Result<super::association::CrmRecordAssociation, CrmError>> + Send;

    /// The items of `entity_types` whose Companies or Contacts property names
    /// a record of the viewer's activity scope (see [`Self::resolve_association`]
    /// for [`super::association::CrmAssociation::Activity`]), in one statement
    /// that reads only the scope's record ids. Not authorized: each item
    /// reaches the caller only through its own source query.
    fn activity_property_edges(
        &self,
        user_id: &str,
        access: Option<&CrmTeamReceipt<MemberTeamRole>>,
        entity_types: &[properties_types::EntityType],
    ) -> impl Future<Output = Result<Vec<super::association::CrmActivityEdge>, CrmError>> + Send;

    /// Contribute eligible stored history from an explicitly consented mailbox.
    /// Team and personal exclusions (including mixed-thread participants) apply
    /// before enrichment and again inside the writer transaction. Queued work
    /// after withdrawal or blocking is safely acknowledged without ingestion.
    ///
    /// `name` is the display name observed for `email` on this user's
    /// link — typically `email_contacts.name`, which the caller looks up
    /// before invoking. The first non-NULL name wins for the
    /// `crm_contacts` row; later populates from other team members can't
    /// overwrite it. Pass `None` when no display name is available.
    ///
    /// `user_email` is the email address registered against `link_id`
    /// (i.e. the user's own mailbox). When the contact's domain matches
    /// the user's, the call is a no-op: intra-company correspondence
    /// would just fill the team's CRM with the team itself.
    ///
    /// Before the populate transaction, this method ensures
    /// `crm_domain_directory` has an entry for the email's domain — if
    /// not, it invokes the
    /// [`crate::company_metadata_resolver::CompanyMetadataResolver`]
    /// and inserts the result (which may be all-NULL when the provider
    /// knows nothing about the domain — that's the negative cache), or a
    /// pending entry for [`CrmServiceImpl::enrich_pending_domains`] when
    /// the resolver is unavailable. The directory write is its own
    /// transaction so the populate tx never holds locks across an HTTP
    /// fetch.
    ///
    /// The historical range/direction on the job are compatibility hints.
    /// Persistence derives the interaction range from currently eligible stored
    /// messages. Sent history may create a company; received-only history updates
    /// an existing company. Company blocks are enforced on writes and reads.
    #[allow(clippy::too_many_arguments)]
    fn populate_contact(
        &self,
        team_id: &uuid::Uuid,
        link_id: &uuid::Uuid,
        user_email: &str,
        email: &str,
        name: Option<&str>,
        first_at: DateTime<Utc>,
        last_at: DateTime<Utc>,
        is_sent: bool,
    ) -> impl Future<Output = Result<(), CrmError>> + Send;

    /// Reverses [`populate_contact`] for one `(link_id, email)`. Drops the
    /// `crm_contact_sources` row, then cascades up to `crm_contacts` and
    /// `crm_companies` (with `crm_domains` cascading via FK) when no
    /// sibling rows remain — except that companies with `email_sync =
    /// false` are preserved so the team's opt-out configuration survives
    /// teardown. See
    /// [`crate::companies_repo::CompaniesRepository::depopulate_contact`].
    ///
    /// Treats malformed emails (missing `@`, empty local-part, empty or
    /// multi-`@` domain) as a no-op rather than an error so that retries
    /// don't pile up on poisoned messages. This is stricter than
    /// [`populate_contact`], which errors on malformed input — depopulate
    /// is a teardown step and we'd rather drop a bad payload than churn
    /// it through the retry path. The caller is expected to gate this
    /// call on a prior check that the link has no other sent messages to
    /// `email`.
    ///
    /// Returns which rows the cascade actually deleted; a malformed email
    /// yields the default (nothing removed).
    fn depopulate_contact(
        &self,
        team_id: &uuid::Uuid,
        link_id: &uuid::Uuid,
        email: &str,
    ) -> impl Future<Output = Result<DepopulateContactOutcome, CrmError>> + Send;

    /// Whether [`depopulate_contact`] would find a contact to act on for
    /// `email` in `team_id`; `false` means it is a no-op for every link.
    /// Callers check this before running an expensive gate that only
    /// matters when there is something to tear down. Malformed emails
    /// return `false`, matching `depopulate_contact`. See
    /// [`crate::companies_repo::CompaniesRepository::has_depopulate_target`].
    fn has_depopulate_target(
        &self,
        team_id: &uuid::Uuid,
        email: &str,
    ) -> impl Future<Output = Result<bool, CrmError>> + Send;

    /// Filters `(link_id, email)` pairs down to those with a live
    /// `crm_contact_sources` row — the pairs a teardown would actually touch.
    /// See
    /// [`crate::companies_repo::CompaniesRepository::link_contact_pairs_with_sources`].
    ///
    /// Used by the nightly cleanup job to prune candidates for contacts CRM
    /// never tracked, before they become one SQS message each.
    fn link_contact_pairs_with_sources(
        &self,
        pairs: &[(uuid::Uuid, String)],
    ) -> impl Future<Output = Result<Vec<(uuid::Uuid, String)>, CrmError>> + Send;

    /// Bulk teardown for one user's email link within one team: deletes
    /// the people and companies only `link_id` added and nobody worked on,
    /// then drops the link's remaining `crm_contact_sources` rows in the
    /// team, so the records someone worked on stay without it. Companies
    /// with `email_sync = false` are preserved. See
    /// [`crate::companies_repo::CompaniesRepository::depopulate_link_in_team`].
    ///
    /// Used by the `DepopulateCrmForUser` backfill step. Unlike
    /// [`depopulate_contact`], this bypasses any per-message gate — the
    /// trigger here is "user is no longer on this team", which makes
    /// the presence of the user's sent messages in `email_messages`
    /// irrelevant.
    fn depopulate_link_in_team(
        &self,
        team_id: &uuid::Uuid,
        link_id: &uuid::Uuid,
    ) -> impl Future<Output = Result<(), CrmError>> + Send;

    /// Returns the team id `macro_id` belongs to, or `None` when the user
    /// has no team membership. See
    /// [`crate::companies_repo::CompaniesRepository::get_team_id_for_user`]
    /// for tie-breaking when the user is on multiple teams.
    fn get_team_id_for_user(
        &self,
        macro_id: &str,
    ) -> impl Future<Output = Result<Option<uuid::Uuid>, CrmError>> + Send;

    /// Returns every team ID associated with `link_id` (member team, enrolled
    /// shared-inbox teams, and when `active_only` is `false` also teams holding
    /// `crm_contact_sources` from this link).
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

    /// Revokes any enrolled promoted shared inbox in `team_id` left without a
    /// live team delegate and returns every `(link_id, token)` queued for
    /// fenced CRM teardown.
    fn revoke_orphaned_shared_inboxes_in_team(
        &self,
        _team_id: &uuid::Uuid,
    ) -> impl Future<Output = Result<Vec<(uuid::Uuid, i64)>, CrmError>> + Send {
        async { Ok(Vec::new()) }
    }

    /// Tears down CRM contributions for `(team_id, link_id)` only if `token`
    /// is still the active queued revocation in `crm_email_teardown_queue`.
    fn depopulate_orphaned_link_in_team(
        &self,
        team_id: &uuid::Uuid,
        link_id: &uuid::Uuid,
        _token: i64,
    ) -> impl Future<Output = Result<(), CrmError>> + Send {
        self.depopulate_link_in_team(team_id, link_id)
    }

    /// Tears down inactive CRM contributions for a departed member's owned link
    /// while leaving any link re-enrolled after rejoining intact.
    fn depopulate_departed_member_link_in_team(
        &self,
        team_id: &uuid::Uuid,
        _departed_user_id: &str,
        link_id: &uuid::Uuid,
    ) -> impl Future<Output = Result<(), CrmError>> + Send {
        self.depopulate_link_in_team(team_id, link_id)
    }

    /// Manually creates a company by name with an optional domain. Any team
    /// member may create one. A supplied domain must be a bare company domain,
    /// not a generic email provider, and unique within the team. Omit it for a
    /// named company without a website; names are not unique identifiers.
    ///
    /// Domain enrichment runs only when a domain is supplied. The display name
    /// remains team-scoped. Neither path requires email contribution consent.
    fn create_company<'a>(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        name: &'a str,
        domain: Option<&'a str>,
    ) -> impl Future<Output = Result<CrmCompanyWithContacts, CrmError>> + Send {
        self.create_company_with_request_id(
            access,
            NewCompany {
                name,
                domain,
                visibility: RecordVisibility::Team,
            },
            None,
        )
    }

    /// Create a company, reusing the recorded ID on replay of the same request.
    /// A [`RecordVisibility::Private`] company is kept to its creator under the
    /// rules of making a record private: only the person's own session, with
    /// private records on for them, may ask
    /// ([`crate::record_visibility::authoring_actor`]).
    fn create_company_with_request_id(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        company: NewCompany<'_>,
        request_id: Option<uuid::Uuid>,
    ) -> impl Future<Output = Result<CrmCompanyWithContacts, CrmError>> + Send;

    /// Manually creates a named contact under an authorized company. The email
    /// is optional; when given it is validated and normalized, but need not
    /// match any company domain: this is an explicit association, separate
    /// from automatic inference.
    /// The contact inherits company visibility; email consent is not required.
    /// A duplicate email in the same company returns
    /// [`CrmError::ContactAlreadyExistsForCompany`].
    fn create_contact<'a>(
        &self,
        access: &CrmCompanyReceipt<ViewAccessLevel>,
        name: &'a str,
        email: Option<&'a str>,
    ) -> impl Future<Output = Result<CrmContact, CrmError>> + Send {
        self.create_contact_with_request_id(access, NewContact::team(name, email), None)
    }

    /// Create a company contact, reusing the recorded ID on replay of the same
    /// request, with its role, LinkedIn profile and numbers checked as their
    /// own edits check them (numbers only while phone writes are on). Kept to
    /// its creator as [`Self::create_company_with_request_id`] keeps a
    /// company; a person at a private company is private through it.
    fn create_contact_with_request_id(
        &self,
        access: &CrmCompanyReceipt<ViewAccessLevel>,
        contact: NewContact<'_>,
        request_id: Option<uuid::Uuid>,
    ) -> impl Future<Output = Result<CrmContact, CrmError>> + Send;

    /// Legacy company exclusion switch. Any member may block; only an admin
    /// or owner may unblock. Blocks apply to ingestion and CRM email access,
    /// while company and contact records remain available.
    fn set_email_sync(
        &self,
        access: &CrmCompanyReceipt<EditAccessLevel>,
        email_sync: bool,
    ) -> impl Future<Output = Result<(), CrmError>> + Send;

    /// Toggle the `hidden` flag on the company addressed by `access`. The
    /// company's contacts cascade with the flag — hide soft-hides every
    /// contact (`hidden = TRUE`), un-hide soft-restores them (`hidden =
    /// FALSE`). Contact rows and `crm_contact_sources` are preserved
    /// across the cycle. Unmarked archives disable email sharing. Restore
    /// resumes it unless a company domain is explicitly blocked. Future marked
    /// archives preserve their sync state through archive retries and restore.
    /// Restore queues consent-aware history. Requires an admin/owner role on
    /// the receipt; returns [`CrmError::AdminRoleRequired`] otherwise. See
    /// [`crate::companies_repo::CompaniesRepository::set_company_hidden_for_viewer`].
    /// Un-hide also copies uncopied legacy deal values into a shared pipeline
    /// in that same transaction; a failed copy leaves the company archived.
    fn set_company_hidden(
        &self,
        access: &CrmCompanyReceipt<EditAccessLevel>,
        hidden: bool,
    ) -> impl Future<Output = Result<(), CrmError>> + Send;

    /// Set the team-scoped display-name override for the company
    /// addressed by `access` (`crm_companies.custom_name`, which every
    /// read path COALESCEs over the global directory name). Any team
    /// member who can see the company may rename it — the same access
    /// model as [`CrmService::create_contact`]; the receipt's role
    /// decides whether a hidden company is reachable. The name is
    /// validated like the creation flows (non-blank, within a sane
    /// length; [`CrmError::InvalidRequest`] otherwise) and is never
    /// written to the global `crm_domain_directory`. See
    /// [`crate::companies_repo::CompaniesRepository::set_company_custom_name_for_viewer`].
    fn set_company_name(
        &self,
        access: &CrmCompanyReceipt<ViewAccessLevel>,
        name: &str,
    ) -> impl Future<Output = Result<(), CrmError>> + Send;

    /// Replace the company's automatic logo with a caller-owned static image,
    /// import a public image, or reset to automatic. Uses the same access as rename.
    fn set_company_logo(
        &self,
        access: &CrmCompanyReceipt<ViewAccessLevel>,
        update: crate::company_logo::CompanyLogoUpdate,
    ) -> impl Future<Output = Result<(), CrmError>> + Send;

    /// Toggle the `hidden` flag on the contact addressed by `access`.
    /// Hiding is a display-only opt-out and does not affect
    /// populate/depopulate. Requires an admin/owner role on the receipt;
    /// returns [`CrmError::AdminRoleRequired`] otherwise.
    fn set_contact_hidden(
        &self,
        access: &CrmContactReceipt<EditAccessLevel>,
        hidden: bool,
    ) -> impl Future<Output = Result<(), CrmError>> + Send;

    /// Set the display name for the contact addressed by `access`
    /// (`crm_contacts.name` — already team-scoped, so unlike company
    /// renames no global directory is involved). Any team member who
    /// can see the contact may rename it — the same access model as
    /// [`CrmService::set_company_name`]; the receipt's role decides
    /// whether a hidden contact is reachable. The name is validated
    /// like the creation flows (non-blank, within a sane length;
    /// [`CrmError::InvalidRequest`] otherwise). See
    /// [`crate::companies_repo::CompaniesRepository::set_contact_name_for_viewer`].
    fn set_contact_name(
        &self,
        access: &CrmContactReceipt<ViewAccessLevel>,
        name: &str,
    ) -> impl Future<Output = Result<(), CrmError>> + Send;

    /// Set (`Some`) or remove (`None`) the LinkedIn profile of the contact
    /// addressed by `access`, for whoever may rename it
    /// ([`CrmService::set_contact_name`]'s access). The link is stored as
    /// `https://www.linkedin.com/in/<slug>`; anything that is not a LinkedIn
    /// profile is [`CrmError::InvalidRequest`]. Returns the contact as it
    /// reads now. Safe to repeat.
    fn set_contact_linkedin(
        &self,
        access: &CrmContactReceipt<ViewAccessLevel>,
        url: Option<&str>,
    ) -> impl Future<Output = Result<CrmContact, CrmError>> + Send;

    /// Set (`Some`) or remove (`None`) the role of the contact addressed by
    /// `access`, such as Owner, with [`CrmService::set_contact_linkedin`]'s
    /// access. The role is stored trimmed on one line; blank or overlong
    /// text is [`CrmError::InvalidRequest`]. Returns the contact as it reads
    /// now. Safe to repeat.
    fn set_contact_role(
        &self,
        access: &CrmContactReceipt<ViewAccessLevel>,
        role: Option<&str>,
    ) -> impl Future<Output = Result<CrmContact, CrmError>> + Send;

    /// Make an address the contact's primary, adding it when the contact does
    /// not hold it yet. Never merges identities; an identical retry is safe.
    fn set_contact_email(
        &self,
        access: &CrmContactReceipt<EditAccessLevel>,
        email: &str,
    ) -> impl Future<Output = Result<CrmContact, CrmError>> + Send;

    /// Add a further address the contact is known by. It must not belong to
    /// another contact in the team, and becomes the primary only when the
    /// contact has none. An identical retry is safe.
    fn add_contact_email(
        &self,
        access: &CrmContactReceipt<EditAccessLevel>,
        email: &str,
    ) -> impl Future<Output = Result<CrmContact, CrmError>> + Send;

    /// Remove one of the contact's addresses. Nothing else is deleted: the
    /// contact stops matching that address's mail. Removing the primary
    /// promotes the oldest address left. The last address on a domain of the
    /// contact's company cannot be removed while the contact is linked to it.
    fn remove_contact_email(
        &self,
        access: &CrmContactReceipt<EditAccessLevel>,
        email: &str,
    ) -> impl Future<Output = Result<CrmContact, CrmError>> + Send;

    /// Add a further domain the organization uses to the company addressed by
    /// `access`, so mail and new contacts from it are filed under this company
    /// instead of a company of its own. Any team member who can see the
    /// company may add one, as anyone may create a company with a domain. It
    /// must be a bare company domain, not a personal or generic email
    /// provider, and must not be tracked by another company of the team:
    /// [`CrmError::CompanyDomainTaken`] names that company when the caller can
    /// see it. The company's name and primary domain never change. A domain
    /// added to a company whose email sync is off is kept out of sync with the
    /// company's other domains. Ensures a directory entry as company creation
    /// does. An identical retry is safe.
    fn add_company_domain(
        &self,
        access: &CrmCompanyReceipt<EditAccessLevel>,
        domain: &str,
    ) -> impl Future<Output = Result<CrmCompanyWithContacts, CrmError>> + Send;

    /// Remove one of the company's domains. Contacts, their addresses and mail
    /// stay; later mail from the domain is filed as it was before the domain
    /// was added. The primary domain stays while the company is named after
    /// it. Explicit blocked-domain entries remain until removed from settings.
    /// Removing a legacy implicit exclusion still requires an admin or owner
    /// ([`CrmError::CompanyDomainAdminRequired`]). An identical retry is safe.
    fn remove_company_domain(
        &self,
        access: &CrmCompanyReceipt<EditAccessLevel>,
        domain: &str,
    ) -> impl Future<Output = Result<CrmCompanyWithContacts, CrmError>> + Send;

    /// Link or switch a personal-email contact's company within its owning team.
    fn set_contact_company(
        &self,
        access: &CrmContactReceipt<EditAccessLevel>,
        company_id: uuid::Uuid,
    ) -> impl Future<Output = Result<CrmContact, CrmError>> + Send;

    /// Remove the contact's company link. A contact with an address on one
    /// of its company's domains cannot be unlinked.
    fn unlink_contact_company(
        &self,
        access: &CrmContactReceipt<EditAccessLevel>,
    ) -> impl Future<Output = Result<CrmContact, CrmError>> + Send;

    /// Batched authorization probe for a CRM-scoped email query. See
    /// [`CompaniesRepository::crm_scope_precheck_for_viewer`].
    fn crm_scope_precheck(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        domains: &[String],
        addresses: &[String],
    ) -> impl Future<Output = Result<CrmScopePrecheck, CrmError>> + Send;

    /// List the team's CRM companies for the soup feed. `user_id` is
    /// required by the `Viewed*` sort variants (per-user
    /// `UserHistory` join); see
    /// [`CompaniesRepository::list_companies_for_soup_for_viewer`].
    ///
    /// `HiddenOnly` requires an admin/owner role on the receipt; the service
    /// returns [`CrmError::AdminRoleRequired`] otherwise. `IncludeHidden`
    /// resolves both active and archived companies for explicit-ID reads by
    /// admins/owners and narrows to active companies for plain members (or
    /// when `company_ids` is empty). `search` narrows the list by shown name
    /// or domain.
    #[allow(clippy::too_many_arguments)]
    fn list_companies_for_soup(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        user_id: &str,
        company_ids: &[uuid::Uuid],
        hidden: CrmCompanyHiddenFilter,
        search: Option<&str>,
        sort: CrmCompanyListSort,
        cursor: Option<CrmCompanySoupCursor>,
        limit: i64,
    ) -> impl Future<Output = Result<Vec<CrmCompanyForSoup>, CrmError>> + Send;

    /// List the contacts of the company addressed by `access`. The
    /// caller's role (encoded in the receipt) decides whether hidden
    /// contacts and a hidden parent company are visible: members see
    /// neither; admin/owner see both. See
    /// [`CompaniesRepository::list_contacts_for_company_for_viewer`].
    fn list_contacts_for_company(
        &self,
        access: &CrmCompanyReceipt<ViewAccessLevel>,
    ) -> impl Future<Output = Result<Vec<CrmContact>, CrmError>> + Send;

    /// One page of the Team list of the company addressed by `access`. The
    /// caller's role decides visibility as in
    /// [`Self::list_contacts_for_company`]. The search text is trimmed and
    /// the page size clamped to [`MAX_COMPANY_CONTACTS_PAGE`]. See
    /// [`CompaniesRepository::list_company_contacts_page_for_viewer`].
    fn list_company_contacts_page(
        &self,
        access: &CrmCompanyReceipt<ViewAccessLevel>,
        query: CrmCompanyContactsQuery,
    ) -> impl Future<Output = Result<CrmCompanyContactsPage, CrmError>> + Send;

    /// Fetch the contact addressed by `access`, scoped to its owning
    /// team, with its company's name and visibility. The receipt's role
    /// decides whether a hidden contact (or one under a hidden company) is
    /// revealed. See [`CompaniesRepository::get_contact_for_team_for_viewer`].
    fn get_contact_for_team(
        &self,
        access: &CrmContactReceipt<ViewAccessLevel>,
    ) -> impl Future<Output = Result<Option<CrmContactDetail>, CrmError>> + Send;

    /// Search the caller's team's contacts by email or name, most recently
    /// interacted first. The caller's role decides whether hidden contacts
    /// and hidden parent companies are visible. `limit` is clamped to
    /// [`MAX_CONTACT_SEARCH_LIMIT`].
    fn search_contacts(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        query: &str,
        limit: u16,
    ) -> impl Future<Output = Result<Vec<CrmContact>, CrmError>> + Send;

    /// The caller's team's other people the caller may see who hold one of
    /// this person's addresses, primary or further, most recently interacted
    /// first, at most [`MAX_SHARED_ADDRESS_CONTACTS`]. The team's people
    /// listings show one person per primary address, so merging people who
    /// share one starts from these. Archived people, and people under archived
    /// companies, are left out.
    fn list_contacts_sharing_addresses(
        &self,
        access: &CrmContactReceipt<ViewAccessLevel>,
    ) -> impl Future<Output = Result<Vec<SharedAddressContact>, CrmError>> + Send;

    /// Fetch the CRM contact matching `email` in the caller's team. The team
    /// receipt keeps the lookup scoped to an authorized team; the caller's
    /// role decides whether hidden contacts and hidden parent companies are
    /// visible. The email is validated and normalized before it crosses the
    /// repository port. Multiple visible matches are an actionable error;
    /// callers must choose a contact ID. Private contact and parent scopes are
    /// restricted to the receipt's actor, including for admins and team owners.
    fn get_contact_by_email(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        email: &str,
    ) -> impl Future<Output = Result<Option<CrmContact>, CrmError>> + Send;

    /// The caller's team's company for `domain`, read like
    /// [`CrmService::get_company_for_team`] without its contacts. The domain
    /// is validated and normalized like a created company's. A member gets
    /// `None` for a hidden company; admins and owners get it. A private company
    /// requires the receipt's actor to own it, regardless of team role.
    fn get_company_by_domain(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        domain: &str,
    ) -> impl Future<Output = Result<Option<CrmCompanyWithContacts>, CrmError>> + Send;

    /// Resolve the valid domains in `domains` to visible, non-archived company
    /// IDs for `access`'s team. Invalid domains are skipped rather than failing
    /// the batch, so callers (such as CSV import) can refuse individual rows.
    /// Private companies match only their owner, regardless of team role.
    fn resolve_visible_company_domains(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        domains: &[String],
    ) -> impl Future<Output = Result<std::collections::HashMap<String, uuid::Uuid>, CrmError>> + Send;

    /// Fetch the company addressed by `access`, hydrated with all
    /// domains, the primary domain's directory metadata, and, when
    /// `include_contacts`, the company's full contact list. The receipt's role decides whether a
    /// hidden company and hidden contacts are revealed. See
    /// [`CompaniesRepository::get_company_for_team_for_viewer`].
    fn get_company_for_team(
        &self,
        access: &CrmCompanyReceipt<ViewAccessLevel>,
        include_contacts: bool,
    ) -> impl Future<Output = Result<Option<CrmCompanyWithContacts>, CrmError>> + Send;

    /// Preview the companies and contacts `user_id` may open, each as its
    /// single read would title it after the access check (see
    /// [`CompaniesRepository::preview_companies`] and
    /// [`CompaniesRepository::preview_contacts`]). Records the viewer may not
    /// open are left out. Takes at most
    /// [`super::previews::MAX_PREVIEW_IDS`] ids of each kind.
    fn preview_records(
        &self,
        user_id: &str,
        company_ids: &[uuid::Uuid],
        contact_ids: &[uuid::Uuid],
    ) -> impl Future<Output = Result<super::previews::CrmPreviews, CrmError>> + Send;

    /// Read the team's CRM configuration. Any team member may read;
    /// a team without a settings row gets the defaults. See
    /// [`CompaniesRepository::get_team_settings`].
    fn get_team_settings(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
    ) -> impl Future<Output = Result<CrmTeamSettings, CrmError>> + Send;

    /// Field-wise partial update of the team's CRM configuration.
    /// Any team member may update the views fields (`team_views`,
    /// `default_team_view_id`); the governance fields (permission
    /// thresholds, `closed_stage_ids`, `exclude_personal_emails`) require an admin/owner role on
    /// the receipt ([`CrmError::SettingsAdminRequired`] otherwise).
    /// `team_views` is replaced whole (last-wins). Returns the
    /// resulting settings. See
    /// [`CompaniesRepository::update_team_settings`].
    fn update_team_settings(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        patch: CrmTeamSettingsPatch,
    ) -> impl Future<Output = Result<CrmTeamSettings, CrmError>> + Send;

    /// Manually creates a contact for the caller's team with a display
    /// `name` and an optional `email` of any domain, without naming a
    /// company. An address at a company's own domain files the contact under
    /// the team's company for that domain, as email sync does
    /// ([`CompaniesRepository::create_contact_for_email_domain`]); a personal
    /// or generic provider address, or none, leaves it without a company
    /// ([`CompaniesRepository::create_contact_for_team`]). Validates like
    /// [`CrmService::create_contact`]. Any team member may create one.
    fn create_team_contact<'a>(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        name: &'a str,
        email: Option<&'a str>,
    ) -> impl Future<Output = Result<CrmContact, CrmError>> + Send {
        self.create_team_contact_with_request_id(access, NewContact::team(name, email), None)
    }

    /// Create a team contact, reusing the recorded ID on replay of the same
    /// request, with [`Self::create_contact_with_request_id`]'s fields and
    /// visibility.
    fn create_team_contact_with_request_id(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        contact: NewContact<'_>,
        request_id: Option<uuid::Uuid>,
    ) -> impl Future<Output = Result<CrmContact, CrmError>> + Send;

    /// Atomically resolves or creates an active visible company for `email`'s
    /// domain and inserts a manual contact under it in one repository
    /// transaction. Used by CSV contact imports so a refused contact
    /// reservation never leaves an orphan company behind.
    fn create_contact_with_domain_company(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        name: &str,
        email: &str,
    ) -> impl Future<Output = Result<CrmContact, CrmError>> + Send;

    /// Create a company for another CRM's import `request`, or return what
    /// the request made before (its merge survivor), or
    /// [`ImportedRecord::Unavailable`] once that was deleted. A caller no
    /// longer in the request's team is refused.
    fn import_company(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        request: ImportRequest,
        name: &str,
        domain: Option<&str>,
    ) -> impl Future<Output = Result<ImportedRecord, CrmError>> + Send {
        let _ = (access, request, name, domain);
        async { Err(import_unsupported()) }
    }

    /// Create a contact for another CRM's import `request`, as
    /// [`Self::import_company`] does. With `completed` false the create stays
    /// unfinished (its further addresses follow) until
    /// [`Self::complete_import`]; a repeat returns the contact and whether it
    /// is finished.
    fn import_contact(
        &self,
        parent: ImportContactParent<'_>,
        request: ImportRequest,
        name: &str,
        email: Option<&str>,
        completed: bool,
    ) -> impl Future<Output = Result<ImportedRecord, CrmError>> + Send {
        let _ = (parent, request, name, email, completed);
        async { Err(import_unsupported()) }
    }

    /// What an import `request` made of a company or contact, when it made
    /// one: the record now (its merge survivor) and whether its create
    /// finished, or [`ImportedRecord::Unavailable`] once deleted; `None` when
    /// it made nothing yet.
    fn imported_record(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        request: ImportRequest,
        kind: ImportRecordKind,
    ) -> impl Future<Output = Result<Option<ImportedRecord>, CrmError>> + Send {
        let _ = (access, request, kind);
        async { Err(import_unsupported()) }
    }

    /// [`Self::imported_record`] without a membership check of its own, for
    /// a replay within a call whose check already ran: a refusal of that
    /// call keeps its one classification instead of a second read's.
    fn replayed_record(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        request: ImportRequest,
        kind: ImportRecordKind,
    ) -> impl Future<Output = Result<Option<ImportedRecord>, CrmError>> + Send {
        let _ = (access, request, kind);
        async { Err(import_unsupported()) }
    }

    /// The company or contact `record_id` an import recorded, as it is now
    /// in the caller's team: itself, else the survivor it was merged into;
    /// `None` once deleted. The caller's membership is checked; visibility
    /// is not.
    fn imported_record_now(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        kind: ImportRecordKind,
        record_id: uuid::Uuid,
    ) -> impl Future<Output = Result<Option<uuid::Uuid>, CrmError>> + Send {
        let _ = (access, kind, record_id);
        async { Err(import_unsupported()) }
    }

    /// Mark an import `request`'s create finished.
    fn complete_import(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        request: ImportRequest,
    ) -> impl Future<Output = Result<(), CrmError>> + Send {
        let _ = (access, request);
        async { Err(import_unsupported()) }
    }

    /// The domains the caller's team keeps out of email sync. Any team
    /// member may read.
    fn list_blocked_domains(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
    ) -> impl Future<Output = Result<Vec<CrmBlockedDomain>, CrmError>> + Send;

    /// Adds a domain to (`blocked = true`) or removes it from the
    /// caller's team blocklist. Blocking excludes matching email contributions
    /// without changing record visibility. A domain covering a member's connected
    /// primary mailbox is refused. Requires an admin/owner role
    /// ([`CrmError::SettingsAdminRequired`] otherwise); the domain must
    /// be a bare domain like "acme.com" ([`CrmError::InvalidRequest`]).
    /// Returns the normalized domain.
    fn set_domain_blocked(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        domain: &str,
        blocked: bool,
    ) -> impl Future<Output = Result<String, CrmError>> + Send;
}

/// What a CRM service without import support answers an import create.
fn import_unsupported() -> CrmError {
    CrmError::InvalidRequest("This CRM does not take imports.".into())
}

fn manual_create_id(
    team_id: uuid::Uuid,
    kind: &str,
    request_id: Option<uuid::Uuid>,
) -> Option<uuid::Uuid> {
    // A caller's retry token must not select an existing record's primary key.
    request_id.map(|id| uuid::Uuid::new_v5(&team_id, format!("{kind}:{id}").as_bytes()))
}

/// Maximum accepted length (in chars) for a manually specified display
/// name (company or contact).
const MAX_DISPLAY_NAME_CHARS: usize = 200;

/// Maximum accepted length for a domain (RFC 1035 limit).
const MAX_DOMAIN_CHARS: usize = 253;

/// Maximum accepted length for a contact email (RFC 3696 errata limit).
const MAX_EMAIL_CHARS: usize = 320;

/// Most contacts one [`CrmService::search_contacts`] call returns. Large
/// enough for the Quick Access feed of a team's recent contacts.
pub const MAX_CONTACT_SEARCH_LIMIT: u16 = 500;

/// The most people [`CrmService::list_contacts_sharing_addresses`] returns.
pub const MAX_SHARED_ADDRESS_CONTACTS: i64 = 50;

/// The most contacts one page of a company's Team list holds.
pub const MAX_COMPANY_CONTACTS_PAGE: i64 = 200;

/// The records a viewer-scoped CRM read covers: every enabled team the
/// viewer belongs to, or the single team of a verified team-scoped bot
/// receipt. A receipt for another viewer is rejected.
fn viewer_scope<'a>(
    user_id: &'a str,
    access: Option<&CrmTeamReceipt<MemberTeamRole>>,
) -> Result<super::contact_listing::CrmContactListScope<'a>, CrmError> {
    use super::contact_listing::CrmContactListScope;
    use entity_access_core::models::{BotReceiptScope, EntityAccessAuth};
    match access.map(|access| (access, access.receipt().auth())) {
        Some((access, EntityAccessAuth::Bot(bot))) => match bot.scope() {
            BotReceiptScope::Team { team_id } if *team_id == access.team_id() => {
                Ok(CrmContactListScope::Team {
                    team_id: *team_id,
                    include_hidden: access.include_hidden(),
                })
            }
            BotReceiptScope::User { acting_user } if acting_user.as_ref() == user_id => {
                Ok(CrmContactListScope::Viewer(user_id))
            }
            _ => Err(CrmError::InvalidRequest(
                "contact listing scope mismatch".into(),
            )),
        },
        Some((_, EntityAccessAuth::Authenticated(user))) if user.as_ref() != user_id => Err(
            CrmError::InvalidRequest("contact listing viewer mismatch".into()),
        ),
        _ => Ok(CrmContactListScope::Viewer(user_id)),
    }
}

/// Validates a user-supplied display name: trims whitespace; must be
/// non-blank and within [`MAX_DISPLAY_NAME_CHARS`].
pub(crate) fn validate_display_name(raw: &str) -> Result<&str, CrmError> {
    let name = raw.trim();
    if name.is_empty() {
        return Err(CrmError::InvalidRequest("name must not be empty".into()));
    }
    if name.chars().count() > MAX_DISPLAY_NAME_CHARS {
        return Err(CrmError::InvalidRequest("name is too long".into()));
    }
    Ok(name)
}

/// Validates and normalizes a user-supplied contact email: trims,
/// lowercases, and requires a `local@domain` shape whose domain passes
/// the same bare-domain shape check as company domains. Generic providers
/// are valid contact addresses; explicit links do not infer an employer.
pub(crate) fn normalize_contact_email(raw: &str) -> Result<String, CrmError> {
    let email = raw.trim().to_ascii_lowercase();
    if email.is_empty() {
        return Err(CrmError::InvalidRequest("email must not be empty".into()));
    }
    if email.len() > MAX_EMAIL_CHARS {
        return Err(CrmError::InvalidRequest("email is too long".into()));
    }
    let invalid =
        || CrmError::InvalidRequest("email must be a valid address like jane@acme.com".into());
    let Some((local, domain)) = email.split_once('@') else {
        return Err(invalid());
    };
    if local.is_empty() || local.chars().any(|c| c.is_whitespace()) {
        return Err(invalid());
    }
    let domain = normalize_company_domain(domain).map_err(|_| invalid())?;
    Ok(format!("{local}@{domain}"))
}

/// Admins and owners see archived companies and may lift a company's
/// exclusion; members do neither.
fn company_domain_editor(access: &CrmCompanyReceipt<EditAccessLevel>) -> CompanyDomainEditor {
    if access.has_admin_role() {
        CompanyDomainEditor::Admin
    } else {
        CompanyDomainEditor::Member
    }
}

/// Validates and normalizes a user-supplied company domain: trims
/// whitespace and trailing dots, then lowercases. Rejects anything that
/// isn't a bare domain like "acme.com" (schemes, paths, emails, ports).
pub(crate) fn normalize_company_domain(raw: &str) -> Result<String, CrmError> {
    let domain = raw.trim().trim_end_matches('.').to_ascii_lowercase();
    if domain.is_empty() {
        return Err(CrmError::InvalidRequest("domain must not be empty".into()));
    }
    if domain.len() > MAX_DOMAIN_CHARS {
        return Err(CrmError::InvalidRequest("domain is too long".into()));
    }
    if domain
        .chars()
        .any(|c| c.is_whitespace() || matches!(c, '@' | '/' | ':' | '?' | '#'))
    {
        return Err(CrmError::InvalidRequest(
            "domain must be a bare domain like acme.com (no scheme, path, or email)".into(),
        ));
    }
    if !domain.contains('.') || domain.starts_with('.') || domain.contains("..") {
        return Err(CrmError::InvalidRequest(
            "domain must be a valid domain like acme.com".into(),
        ));
    }
    Ok(domain)
}

/// Splits an observed address into `(trimmed email, domain)` for the
/// depopulate path. `None` (logged) when it has no `@`, an empty part, or
/// more than one `@`.
fn split_depopulate_email(email: &str) -> Option<(&str, &str)> {
    let email = email.trim();
    let Some((local_part, domain)) = email.split_once('@') else {
        tracing::debug!(email, "skipping malformed email (no '@')");
        return None;
    };
    if local_part.is_empty() || domain.is_empty() || domain.contains('@') {
        tracing::debug!(
            email,
            "skipping malformed email (empty part or multiple '@')"
        );
        return None;
    }
    Some((email, domain))
}

/// Implementation of [`CrmService`] backed by a [`CompaniesRepository`]
/// and a [`CompanyMetadataResolver`].
#[derive(Debug)]
pub struct CrmServiceImpl<CR, R>
where
    CR: CompaniesRepository,
    R: CompanyMetadataResolver,
{
    /// The underlying companies repository
    pub(super) companies_repository: CR,
    /// Resolver consulted when `crm_domain_directory` has no entry for a
    /// given domain, and for pending entries in
    /// [`CrmServiceImpl::enrich_pending_domains`]. The resolver itself is
    /// best-effort — when it is unavailable the entry stays pending.
    metadata_resolver: R,
    pub(super) company_logo_images:
        Option<std::sync::Arc<dyn crate::company_logo::CompanyLogoImages>>,
    /// Absent means thread-exclusion writes are unavailable.
    thread_exclusion_gate: Option<std::sync::Arc<dyn super::email_privacy::ThreadExclusionGate>>,
    /// Absent or failed evaluation refuses secondary and shared-inbox opt-in.
    multi_inbox_email_gate: Option<std::sync::Arc<dyn super::email_privacy::MultiInboxEmailGate>>,
    /// Absent or failed evaluation refuses new policy grants.
    selective_email_gate: Option<std::sync::Arc<dyn super::email_policy_api::SelectiveEmailGate>>,
    phone_rollout: Option<std::sync::Arc<dyn super::contact_phones::ContactPhonesGate>>,
    /// Absent means no move makes a Team person private.
    private_records_gate: Option<std::sync::Arc<dyn super::record_visibility::PrivateRecordsGate>>,
    /// Absent means no one hears of a record's field edits until they read it again.
    pub(super) record_changes: Option<std::sync::Arc<dyn super::record_changes::RecordChanges>>,
}

impl<CR, R> Clone for CrmServiceImpl<CR, R>
where
    CR: CompaniesRepository,
    R: CompanyMetadataResolver,
{
    fn clone(&self) -> Self {
        Self {
            companies_repository: self.companies_repository.clone(),
            metadata_resolver: self.metadata_resolver.clone(),
            company_logo_images: self.company_logo_images.clone(),
            thread_exclusion_gate: self.thread_exclusion_gate.clone(),
            multi_inbox_email_gate: self.multi_inbox_email_gate.clone(),
            selective_email_gate: self.selective_email_gate.clone(),
            phone_rollout: self.phone_rollout.clone(),
            private_records_gate: self.private_records_gate.clone(),
            record_changes: self.record_changes.clone(),
        }
    }
}

impl<CR, R> CrmServiceImpl<CR, R>
where
    CR: CompaniesRepository,
    R: CompanyMetadataResolver,
{
    /// Recover a live request whose coalesced hints were lost. Direction comes
    /// only from currently eligible stored mail, never from a guessed sent flag.
    #[tracing::instrument(skip_all, fields(%team_id, %link_id), err)]
    pub async fn populate_contact_without_hints(
        &self,
        team_id: &uuid::Uuid,
        link_id: &uuid::Uuid,
        user_email: &str,
        email: &str,
        name: Option<&str>,
    ) -> Result<(), CrmError> {
        self.populate_contact_with_hints(team_id, link_id, user_email, email, name, None)
            .await
    }

    async fn populate_contact_with_hints(
        &self,
        team_id: &uuid::Uuid,
        link_id: &uuid::Uuid,
        user_email: &str,
        email: &str,
        name: Option<&str>,
        hints: Option<(DateTime<Utc>, DateTime<Utc>, bool)>,
    ) -> Result<(), CrmError> {
        let email = email.trim();
        let Some((local_part, domain)) = email.split_once('@') else {
            return Err(CrmError::StorageLayerError(anyhow::anyhow!(
                "email has no '@' separator"
            )));
        };
        if local_part.is_empty() {
            return Err(CrmError::StorageLayerError(anyhow::anyhow!(
                "email has an empty local part"
            )));
        }
        if domain.is_empty() {
            return Err(CrmError::StorageLayerError(anyhow::anyhow!(
                "email has an empty domain"
            )));
        }

        if is_automated_recipient(
            &local_part.to_ascii_lowercase(),
            &domain.to_ascii_lowercase(),
        ) {
            return Ok(());
        }

        // Skip the mailbox's own address (even on a personal provider) and
        // colleagues on the mailbox's own company domain. Multi-mailbox
        // own-address and own-domain exclusion across the owner's other live
        // or actively-sharing links is enforced atomically inside
        // `may_contribute_contact` and the write-time authority recheck.
        if email.eq_ignore_ascii_case(user_email.trim())
            || (!is_personal_email_domain(domain)
                && user_email.trim().split_once('@').is_some_and(
                    |(user_local_part, user_domain)| {
                        !user_local_part.is_empty()
                            && !user_domain.is_empty()
                            && !user_domain.contains('@')
                            && user_domain.eq_ignore_ascii_case(domain)
                    },
                ))
        {
            tracing::debug!(
                domain,
                "Skipping CRM populate for contact on the user's own address or domain"
            );
            return Ok(());
        }

        if !self
            .companies_repository
            .may_contribute_contact(*team_id, *link_id, email)
            .await?
        {
            return Ok(());
        }

        // Other generic domains (SaaS vendors, consumer brands, bulk
        // senders, disposable inboxes) are product traffic, not
        // relationships.
        if !is_personal_email_domain(domain) && is_generic_email_domain(domain) {
            tracing::debug!(
                domain,
                "Skipping CRM populate for generic email provider domain"
            );
            return Ok(());
        }

        // Personal mail providers (gmail, yahoo, …) never key a company:
        // one would swallow every contact on the provider. They file as
        // company-less only when no identity exists, retaining a unique
        // existing contact and its manual company. The repository still
        // checks whether the team lets personal emails in.
        if is_personal_email_domain(domain) {
            return self
                .companies_repository
                .populate_unfiled_contact(team_id, link_id, domain, email, name)
                .await;
        }

        let (first_at, last_at, is_sent) = match hints {
            Some(hints) => hints,
            None => {
                let Some(interaction) = self
                    .companies_repository
                    .live_contact_interactions(*team_id, *link_id, email)
                    .await?
                else {
                    return Ok(());
                };
                (
                    interaction.first_at,
                    interaction.last_at,
                    interaction.is_sent,
                )
            }
        };

        // Ensure `crm_domain_directory` has an entry for this domain
        // before the populate tx — the populate tx no longer carries any
        // name metadata of its own, and we don't want to hold its
        // advisory lock across an HTTP fetch. The directory upsert is
        // its own transaction, idempotent under concurrent populates
        // for the same domain (first-write-wins via the unique index
        // on `LOWER(domain)`).
        //
        // Skip the resolve when `is_sent=false`: a received-direction
        // populate never inserts a new `crm_companies` row, so we don't
        // need to seed metadata. If the domain is already tracked the
        // directory entry was written when its first sent message
        // populated; if it isn't tracked, this call will no-op in the
        // repo anyway.
        if is_sent {
            self.ensure_domain_directory_entry(domain).await?;
        }

        self.companies_repository
            .populate_contact(
                team_id, link_id, domain, email, name, first_at, last_at, is_sent,
            )
            .await
    }

    /// Creates a new CrmServiceImpl
    pub fn new(companies_repository: CR, metadata_resolver: R) -> Self {
        Self {
            companies_repository,
            metadata_resolver,
            company_logo_images: None,
            thread_exclusion_gate: None,
            multi_inbox_email_gate: None,
            selective_email_gate: None,
            phone_rollout: Default::default(),
            private_records_gate: None,
            record_changes: None,
        }
    }

    /// Tell a record's viewers when its own fields change.
    pub fn with_record_changes(
        mut self,
        changes: std::sync::Arc<dyn super::record_changes::RecordChanges>,
    ) -> Self {
        self.record_changes = Some(changes);
        self
    }

    /// Supply static image storage for custom company logo writes.
    pub fn with_company_logo_images(
        mut self,
        images: std::sync::Arc<dyn crate::company_logo::CompanyLogoImages>,
    ) -> Self {
        self.company_logo_images = Some(images);
        self
    }

    /// Supply the rollout gate shared by every phone write path; otherwise writes stay off.
    pub fn with_phone_rollout(
        mut self,
        rollout: std::sync::Arc<dyn super::contact_phones::ContactPhonesGate>,
    ) -> Self {
        self.phone_rollout = Some(rollout);
        self
    }

    async fn phone_writes_enabled(&self) -> Result<bool, CrmError> {
        match &self.phone_rollout {
            Some(gate) => gate.enabled().await,
            None => Ok(false),
        }
    }

    /// Refuses a phone write while the rollout is off or couldn't be read.
    async fn require_phone_writes(&self) -> Result<(), CrmError> {
        if self.phone_writes_enabled().await? {
            Ok(())
        } else {
            Err(CrmError::ContactPhonesUnavailable)
        }
    }

    /// Supply the rollout gate for rule authoring; stored restrictions are unconditional.
    pub fn with_selective_email_gate(
        mut self,
        gate: std::sync::Arc<dyn super::email_policy_api::SelectiveEmailGate>,
    ) -> Self {
        self.selective_email_gate = Some(gate);
        self
    }

    /// Supply the private-records rollout gate; otherwise no move makes a
    /// Team person private.
    pub fn with_private_records_gate(
        mut self,
        gate: std::sync::Arc<dyn super::record_visibility::PrivateRecordsGate>,
    ) -> Self {
        self.private_records_gate = Some(gate);
        self
    }

    /// Supply the rollout gate for thread-exclusion writes; otherwise they stay off.
    pub fn with_thread_exclusion_gate(
        mut self,
        gate: std::sync::Arc<dyn super::email_privacy::ThreadExclusionGate>,
    ) -> Self {
        self.thread_exclusion_gate = Some(gate);
        self
    }

    /// Supply the rollout gate for secondary and shared-inbox opt-in; otherwise they stay off.
    pub fn with_multi_inbox_email_gate(
        mut self,
        gate: std::sync::Arc<dyn super::email_privacy::MultiInboxEmailGate>,
    ) -> Self {
        self.multi_inbox_email_gate = Some(gate);
        self
    }

    /// Whether the caller may opt in secondary or promoted shared inboxes.
    pub(super) async fn multi_inbox_email_available(
        &self,
        caller: macro_user_id::user_id::MacroUserIdStr<'_>,
    ) -> bool {
        match &self.multi_inbox_email_gate {
            Some(gate) => gate.enabled_for(caller).await,
            None => false,
        }
    }

    /// Resolves one batch of pending `crm_domain_directory` entries
    /// whose domain some team still tracks, and returns how many were
    /// claimed. Each entry gets at most [`MAX_ENRICHMENT_ATTEMPTS`]
    /// attempts, spaced [`ENRICHMENT_RETRY_AFTER`] apart; an entry the
    /// resolver keeps failing on stays pending (read paths show the
    /// domain) and is not claimed again. Team-scoped
    /// `crm_companies.custom_name` overrides are never touched — they win
    /// over the directory name on every read path.
    ///
    /// Only meaningful with a real resolver: with
    /// `NoOpCompanyMetadataResolver`
    /// every claim would burn an attempt.
    #[tracing::instrument(
        name = "crm.enrich_pending_domains",
        skip(self),
        fields(claimed, resolved),
        err
    )]
    pub async fn enrich_pending_domains(&self) -> Result<usize, CrmError> {
        let domains = self
            .companies_repository
            .claim_pending_domains(
                ENRICHMENT_BATCH_SIZE,
                MAX_ENRICHMENT_ATTEMPTS,
                Utc::now() - ENRICHMENT_RETRY_AFTER,
            )
            .await?;

        let mut resolved = 0;
        for domain in &domains {
            let DomainResolution::Resolved(metadata) = self.metadata_resolver.resolve(domain).await
            else {
                continue;
            };
            // One failed write leaves that entry pending for a later
            // attempt; it must not drop the rest of the batch.
            if self
                .companies_repository
                .upsert_domain_metadata(domain, &metadata)
                .await
                .inspect_err(|error| {
                    tracing::warn!(?error, domain, "failed to store enriched domain metadata")
                })
                .is_ok()
            {
                resolved += 1;
            }
        }

        let span = tracing::Span::current();
        span.record("claimed", domains.len());
        span.record("resolved", resolved);
        Ok(domains.len())
    }

    /// Ensures `crm_domain_directory` has an entry for `domain`: resolves
    /// it when the domain has none, storing a pending entry instead when
    /// the resolver is unavailable.
    pub(super) async fn ensure_domain_directory_entry(&self, domain: &str) -> Result<(), CrmError> {
        if self
            .companies_repository
            .lookup_domain_metadata(domain)
            .await?
            .is_some()
        {
            return Ok(());
        }
        match self.metadata_resolver.resolve(domain).await {
            DomainResolution::Resolved(metadata) => {
                self.companies_repository
                    .upsert_domain_metadata(domain, &metadata)
                    .await
            }
            DomainResolution::Unavailable => {
                self.companies_repository
                    .insert_pending_domain(domain)
                    .await
            }
        }
    }
}

/// Pending directory entries one [`CrmServiceImpl::enrich_pending_domains`]
/// pass claims. Passes run on a fixed interval, so this caps the resolver
/// call rate.
const ENRICHMENT_BATCH_SIZE: i64 = 10;

/// Enrichment attempts after which a pending directory entry is left alone.
const MAX_ENRICHMENT_ATTEMPTS: i16 = 5;

/// Minimum gap between enrichment attempts for one directory entry; also
/// how long a claim by a worker that died mid-batch blocks other workers.
const ENRICHMENT_RETRY_AFTER: TimeDelta = TimeDelta::hours(6);

impl<CR, R> CrmService for CrmServiceImpl<CR, R>
where
    CR: CompaniesRepository,
    R: CompanyMetadataResolver,
{
    #[tracing::instrument(skip_all, fields(%team_id, %link_id), err)]
    #[allow(clippy::too_many_arguments)]
    async fn populate_contact(
        &self,
        team_id: &uuid::Uuid,
        link_id: &uuid::Uuid,
        user_email: &str,
        email: &str,
        name: Option<&str>,
        first_at: DateTime<Utc>,
        last_at: DateTime<Utc>,
        is_sent: bool,
    ) -> Result<(), CrmError> {
        self.populate_contact_with_hints(
            team_id,
            link_id,
            user_email,
            email,
            name,
            Some((first_at, last_at, is_sent)),
        )
        .await
    }

    #[tracing::instrument(skip(self), err)]
    async fn depopulate_contact(
        &self,
        team_id: &uuid::Uuid,
        link_id: &uuid::Uuid,
        email: &str,
    ) -> Result<DepopulateContactOutcome, CrmError> {
        let Some((email, domain)) = split_depopulate_email(email) else {
            return Ok(DepopulateContactOutcome::default());
        };
        self.companies_repository
            .depopulate_contact(team_id, link_id, domain, email)
            .await
    }

    #[tracing::instrument(skip(self, email), err)]
    async fn has_depopulate_target(
        &self,
        team_id: &uuid::Uuid,
        email: &str,
    ) -> Result<bool, CrmError> {
        let Some((email, domain)) = split_depopulate_email(email) else {
            return Ok(false);
        };
        self.companies_repository
            .has_depopulate_target(team_id, domain, email)
            .await
    }

    #[tracing::instrument(skip(self, pairs), fields(pair_count = pairs.len()), err)]
    async fn link_contact_pairs_with_sources(
        &self,
        pairs: &[(uuid::Uuid, String)],
    ) -> Result<Vec<(uuid::Uuid, String)>, CrmError> {
        self.companies_repository
            .link_contact_pairs_with_sources(pairs)
            .await
    }

    #[tracing::instrument(skip(self), err)]
    async fn depopulate_link_in_team(
        &self,
        team_id: &uuid::Uuid,
        link_id: &uuid::Uuid,
    ) -> Result<(), CrmError> {
        self.companies_repository
            .depopulate_link_in_team(team_id, link_id)
            .await
    }

    #[tracing::instrument(skip_all, err)]
    async fn current_member_authority(
        &self,
        user_id: &str,
    ) -> Result<Option<super::companies_repo::CrmMemberAuthority>, CrmError> {
        self.companies_repository
            .current_member_authority(user_id)
            .await
    }

    #[tracing::instrument(skip_all, err)]
    async fn get_team_id_for_user(&self, macro_id: &str) -> Result<Option<uuid::Uuid>, CrmError> {
        self.companies_repository
            .get_team_id_for_user(macro_id)
            .await
    }

    #[tracing::instrument(skip_all, fields(link_id = %link_id, active_only), err)]
    async fn get_team_ids_for_link(
        &self,
        link_id: &uuid::Uuid,
        owner_macro_id: &str,
        active_only: bool,
    ) -> Result<Vec<uuid::Uuid>, CrmError> {
        self.companies_repository
            .get_team_ids_for_link(link_id, owner_macro_id, active_only)
            .await
    }

    #[tracing::instrument(skip_all, fields(team_id = %team_id), err)]
    async fn revoke_orphaned_shared_inboxes_in_team(
        &self,
        team_id: &uuid::Uuid,
    ) -> Result<Vec<(uuid::Uuid, i64)>, CrmError> {
        self.companies_repository
            .revoke_orphaned_shared_inboxes_in_team(team_id)
            .await
    }

    #[tracing::instrument(skip_all, fields(team_id = %team_id, link_id = %link_id, token), err)]
    async fn depopulate_orphaned_link_in_team(
        &self,
        team_id: &uuid::Uuid,
        link_id: &uuid::Uuid,
        token: i64,
    ) -> Result<(), CrmError> {
        self.companies_repository
            .depopulate_orphaned_link_in_team(team_id, link_id, token)
            .await
    }

    #[tracing::instrument(skip_all, fields(team_id = %team_id, link_id = %link_id), err)]
    async fn depopulate_departed_member_link_in_team(
        &self,
        team_id: &uuid::Uuid,
        departed_user_id: &str,
        link_id: &uuid::Uuid,
    ) -> Result<(), CrmError> {
        self.companies_repository
            .depopulate_departed_member_link_in_team(team_id, departed_user_id, link_id)
            .await
    }

    #[tracing::instrument(skip_all, fields(team_id = %access.team_id(), visibility = ?company.visibility), err)]
    async fn create_company_with_request_id(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        company: NewCompany<'_>,
        request_id: Option<uuid::Uuid>,
    ) -> Result<CrmCompanyWithContacts, CrmError> {
        self.create_company_as(
            access,
            company,
            manual_create_id(access.team_id(), "company", request_id),
            None,
        )
        .await
    }

    #[tracing::instrument(skip_all, fields(team_id = %access.team_id(), visibility = ?contact.visibility, phones = contact.phones.len()), err)]
    async fn create_contact_with_request_id(
        &self,
        access: &CrmCompanyReceipt<ViewAccessLevel>,
        contact: NewContact<'_>,
        request_id: Option<uuid::Uuid>,
    ) -> Result<CrmContact, CrmError> {
        self.create_company_contact_as(
            access,
            contact,
            manual_create_id(access.team_id(), "contact", request_id),
            None,
        )
        .await
    }

    #[tracing::instrument(skip(self, access), err)]
    async fn set_email_sync(
        &self,
        access: &CrmCompanyReceipt<EditAccessLevel>,
        email_sync: bool,
    ) -> Result<(), CrmError> {
        if email_sync && !access.has_admin_role() {
            return Err(CrmError::AdminRoleRequired);
        }
        let team_id = access.team_id();
        let company_id = access.company_id()?;
        self.companies_repository
            .set_email_sync_for_viewer(&team_id, &company_id, email_sync, access.member_user())
            .await?;
        self.record_changed(ChangedRecord::Company(company_id));
        Ok(())
    }

    #[tracing::instrument(skip(self, access), err)]
    async fn set_company_hidden(
        &self,
        access: &CrmCompanyReceipt<EditAccessLevel>,
        hidden: bool,
    ) -> Result<(), CrmError> {
        if !access.has_admin_role() {
            return Err(CrmError::AdminRoleRequired);
        }
        let team_id = access.team_id();
        let company_id = access.company_id()?;
        let actor = access.member_user();
        // Its Team people follow the company, as in a visibility change: the
        // company's viewers stand for theirs. Private people are told to
        // their owner, the only one who saw them.
        let viewers_before = self
            .viewers_before(&[ChangedRecord::Company(company_id)], hidden)
            .await
            .into_iter()
            .flat_map(|viewers| viewers.users)
            .collect();
        let people = self
            .companies_repository
            .set_company_hidden_for_viewer(&team_id, &company_id, hidden, actor)
            .await?;
        self.company_visibility_changed(company_id, people.team, viewers_before);
        self.owned_people_changed(people.private, hidden);
        Ok(())
    }

    #[tracing::instrument(skip(self, access), err)]
    async fn set_company_name(
        &self,
        access: &CrmCompanyReceipt<ViewAccessLevel>,
        name: &str,
    ) -> Result<(), CrmError> {
        let name = validate_display_name(name)?;
        let team_id = access.team_id();
        let company_id = access.company_id()?;
        self.companies_repository
            .set_company_custom_name_for_viewer(
                &team_id,
                &company_id,
                name,
                access.include_hidden(),
                access.member_user(),
            )
            .await?;
        self.record_changed(ChangedRecord::Company(company_id));
        Ok(())
    }

    async fn set_company_logo(
        &self,
        access: &CrmCompanyReceipt<ViewAccessLevel>,
        update: crate::company_logo::CompanyLogoUpdate,
    ) -> Result<(), CrmError> {
        self.update_company_logo(access, update).await
    }

    #[tracing::instrument(skip(self, access), err)]
    async fn set_contact_hidden(
        &self,
        access: &CrmContactReceipt<EditAccessLevel>,
        hidden: bool,
    ) -> Result<(), CrmError> {
        if !access.has_admin_role() {
            return Err(CrmError::AdminRoleRequired);
        }
        let team_id = access.team_id();
        let contact_id = access.contact_id()?;
        let records = vec![ChangedRecord::Contact(contact_id)];
        let viewers_before = self.viewers_before(&records, hidden).await;
        self.companies_repository
            .set_contact_hidden_for_viewer(&team_id, &contact_id, hidden, access.member_user())
            .await?;
        self.visibility_changed(records, viewers_before);
        Ok(())
    }

    #[tracing::instrument(skip(self, access), err)]
    async fn set_contact_name(
        &self,
        access: &CrmContactReceipt<ViewAccessLevel>,
        name: &str,
    ) -> Result<(), CrmError> {
        let name = validate_display_name(name)?;
        let team_id = access.team_id();
        let contact_id = access.contact_id()?;
        self.companies_repository
            .set_contact_name_for_viewer(
                &team_id,
                &contact_id,
                name,
                access.include_hidden(),
                access.member_user(),
            )
            .await?;
        self.record_changed(ChangedRecord::Contact(contact_id));
        Ok(())
    }

    async fn phone_numbers_enabled(&self) -> Result<bool, CrmError> {
        self.phone_writes_enabled().await
    }

    #[tracing::instrument(skip_all, fields(team_id = %access.team_id(), count = phones.len() as i64), err)]
    async fn set_contact_phones(
        &self,
        access: &CrmContactReceipt<ViewAccessLevel>,
        phones: &[String],
    ) -> Result<CrmContact, CrmError> {
        self.require_phone_writes().await?;
        let contact_id = access.contact_id()?;
        let actor = access.member_user();
        let current = self
            .companies_repository
            .get_contact_for_team_for_viewer(
                &access.team_id(),
                &contact_id,
                access.include_hidden(),
                actor,
            )
            .await?
            .ok_or(CrmError::ContactNotFoundForTeam)?;
        let phones = parse_contact_phones_with_limit(
            phones,
            MAX_CONTACT_PHONES.max(current.phones.len()),
            &current.phones,
        )?;
        self.companies_repository
            .set_contact_phones_for_viewer(
                &access.team_id(),
                &contact_id,
                &phones,
                access.include_hidden(),
                actor,
            )
            .await?
            .ok_or(CrmError::ContactNotFoundForTeam)?;
        self.record_changed(ChangedRecord::Contact(contact_id));
        self.companies_repository
            .get_contact_for_team_for_viewer(
                &access.team_id(),
                &contact_id,
                access.include_hidden(),
                actor,
            )
            .await?
            .ok_or(CrmError::ContactNotFoundForTeam)
    }

    #[tracing::instrument(skip_all, fields(team_id = %access.team_id(), count = phones.len() as i64), err)]
    async fn append_contact_phones(
        &self,
        access: &CrmContactReceipt<ViewAccessLevel>,
        phones: &[String],
    ) -> Result<CrmContact, CrmError> {
        self.require_phone_writes().await?;
        let contact_id = access.contact_id()?;
        let actor = access.member_user();
        let current = self
            .companies_repository
            .get_contact_for_team_for_viewer(
                &access.team_id(),
                &contact_id,
                access.include_hidden(),
                actor,
            )
            .await?
            .ok_or(CrmError::ContactNotFoundForTeam)?;
        let phones = super::contact_phones::parse_contact_phones(phones, &current.phones)?;
        let phones: Vec<_> = phones
            .into_iter()
            .map(|phone| (contact_id, phone))
            .collect();
        self.companies_repository
            .add_contact_phones_for_viewer(
                &access.team_id(),
                &phones,
                PhoneSource::Csv,
                access.include_hidden(),
                actor,
            )
            .await?;
        self.record_changed(ChangedRecord::Contact(contact_id));
        self.companies_repository
            .get_contact_for_team_for_viewer(
                &access.team_id(),
                &contact_id,
                access.include_hidden(),
                actor,
            )
            .await?
            .ok_or(CrmError::ContactNotFoundForTeam)
    }

    #[tracing::instrument(skip_all, fields(team_id = %access.team_id(), count = phones.len() as i64), err)]
    async fn import_contact_phones(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        phones: &[(uuid::Uuid, PhoneNumber)],
    ) -> Result<u64, CrmError> {
        self.require_phone_writes().await?;
        access.check_access(&self.companies_repository).await?;
        self.companies_repository
            .add_contact_phones_for_viewer(
                &access.team_id(),
                phones,
                PhoneSource::Csv,
                access.include_hidden(),
                access.member_user(),
            )
            .await
    }

    #[tracing::instrument(skip_all, fields(team_id = %access.team_id(), cleared = url.is_none()), err)]
    async fn set_contact_linkedin(
        &self,
        access: &CrmContactReceipt<ViewAccessLevel>,
        url: Option<&str>,
    ) -> Result<CrmContact, CrmError> {
        let url = url
            .map(super::contact_linkedin::linkedin_profile_url)
            .transpose()?;
        let team_id = access.team_id();
        let contact_id = access.contact_id()?;
        let include_hidden = access.include_hidden();
        let actor = access.member_user();
        self.companies_repository
            .set_contact_linkedin_for_viewer(
                &team_id,
                &contact_id,
                url.as_deref(),
                include_hidden,
                actor,
            )
            .await?;
        self.record_changed(ChangedRecord::Contact(contact_id));
        self.companies_repository
            .get_contact_for_team_for_viewer(&team_id, &contact_id, include_hidden, actor)
            .await?
            .ok_or(CrmError::ContactNotFoundForTeam)
    }

    #[tracing::instrument(skip_all, fields(team_id = %access.team_id(), cleared = role.is_none()), err)]
    async fn set_contact_role(
        &self,
        access: &CrmContactReceipt<ViewAccessLevel>,
        role: Option<&str>,
    ) -> Result<CrmContact, CrmError> {
        let role = role.map(super::contact_role::contact_role).transpose()?;
        let team_id = access.team_id();
        let contact_id = access.contact_id()?;
        let include_hidden = access.include_hidden();
        let actor = access.member_user();
        self.companies_repository
            .set_contact_role_for_viewer(
                &team_id,
                &contact_id,
                role.as_deref(),
                include_hidden,
                actor,
            )
            .await?;
        self.record_changed(ChangedRecord::Contact(contact_id));
        self.companies_repository
            .get_contact_for_team_for_viewer(&team_id, &contact_id, include_hidden, actor)
            .await?
            .ok_or(CrmError::ContactNotFoundForTeam)
    }

    #[tracing::instrument(skip_all, fields(team_id = %access.team_id()), err)]
    async fn set_contact_email(
        &self,
        access: &CrmContactReceipt<EditAccessLevel>,
        email: &str,
    ) -> Result<CrmContact, CrmError> {
        let email = normalize_contact_email(email)?;
        self.companies_repository
            .update_contact_for_viewer(
                &access.team_id(),
                &access.contact_id()?,
                &super::contact_update::ContactFieldUpdate::Email(email),
                access.include_hidden(),
                access.member_user(),
                false,
            )
            .await
            .inspect(|contact| self.record_changed(ChangedRecord::Contact(contact.id)))
    }

    #[tracing::instrument(skip_all, fields(team_id = %access.team_id()), err)]
    async fn set_contact_company(
        &self,
        access: &CrmContactReceipt<EditAccessLevel>,
        company_id: uuid::Uuid,
    ) -> Result<CrmContact, CrmError> {
        // Moving a Team person under the caller's private company makes them
        // private, and moving them out shares them again: the authorization of
        // changing their visibility directly. Like making them private, the
        // move tells whoever loses them to drop them.
        let authority = super::record_visibility::VisibilityAuthority::of(
            &self.private_records_gate,
            access.receipt().auth(),
        )
        .await;
        let contact_id = access.contact_id()?;
        let records = vec![ChangedRecord::Contact(contact_id)];
        let viewers_before = self.viewers_before(&records, authority.granted()).await;
        let contact = self
            .companies_repository
            .update_contact_for_viewer(
                &access.team_id(),
                &contact_id,
                &super::contact_update::ContactFieldUpdate::Company(company_id),
                access.include_hidden(),
                access.member_user(),
                authority.granted(),
            )
            .await
            .map_err(|error| authority.refusal(error))?;
        self.visibility_changed(records, viewers_before);
        Ok(contact)
    }

    #[tracing::instrument(skip_all, fields(team_id = %access.team_id()), err)]
    async fn add_contact_email(
        &self,
        access: &CrmContactReceipt<EditAccessLevel>,
        email: &str,
    ) -> Result<CrmContact, CrmError> {
        let email = normalize_contact_email(email)?;
        self.companies_repository
            .update_contact_for_viewer(
                &access.team_id(),
                &access.contact_id()?,
                &super::contact_update::ContactFieldUpdate::AddEmail(email),
                access.include_hidden(),
                access.member_user(),
                false,
            )
            .await
            .inspect(|contact| self.record_changed(ChangedRecord::Contact(contact.id)))
    }

    #[tracing::instrument(skip_all, fields(team_id = %access.team_id()), err)]
    async fn remove_contact_email(
        &self,
        access: &CrmContactReceipt<EditAccessLevel>,
        email: &str,
    ) -> Result<CrmContact, CrmError> {
        let email = normalize_contact_email(email)?;
        self.companies_repository
            .update_contact_for_viewer(
                &access.team_id(),
                &access.contact_id()?,
                &super::contact_update::ContactFieldUpdate::RemoveEmail(email),
                access.include_hidden(),
                access.member_user(),
                false,
            )
            .await
            .inspect(|contact| self.record_changed(ChangedRecord::Contact(contact.id)))
    }

    #[tracing::instrument(
        name = "crm.add_company_domain",
        skip_all,
        fields(team_id = %access.team_id()),
        err
    )]
    async fn add_company_domain(
        &self,
        access: &CrmCompanyReceipt<EditAccessLevel>,
        domain: &str,
    ) -> Result<CrmCompanyWithContacts, CrmError> {
        let domain = normalize_company_domain(domain)?;
        if is_generic_email_domain(&domain) {
            return Err(CrmError::InvalidRequest(
                "generic email provider domains cannot be added to crm companies".into(),
            ));
        }
        let company_id = access.company_id()?;
        self.ensure_domain_directory_entry(&domain).await?;

        self.companies_repository
            .update_company_domains(
                &access.team_id(),
                &company_id,
                &CompanyDomainUpdate::Add(domain),
                company_domain_editor(access),
                access.member_user(),
            )
            .await
            .inspect(|company| self.record_changed(ChangedRecord::Company(company.company.id)))
    }

    #[tracing::instrument(
        name = "crm.remove_company_domain",
        skip_all,
        fields(team_id = %access.team_id()),
        err
    )]
    async fn remove_company_domain(
        &self,
        access: &CrmCompanyReceipt<EditAccessLevel>,
        domain: &str,
    ) -> Result<CrmCompanyWithContacts, CrmError> {
        let domain = normalize_company_domain(domain)?;
        self.companies_repository
            .update_company_domains(
                &access.team_id(),
                &access.company_id()?,
                &CompanyDomainUpdate::Remove(domain),
                company_domain_editor(access),
                access.member_user(),
            )
            .await
            .inspect(|company| self.record_changed(ChangedRecord::Company(company.company.id)))
    }

    #[tracing::instrument(skip_all, fields(team_id = %access.team_id()), err)]
    async fn unlink_contact_company(
        &self,
        access: &CrmContactReceipt<EditAccessLevel>,
    ) -> Result<CrmContact, CrmError> {
        // Unlinking a person from a private company shares them again.
        let authority = super::record_visibility::VisibilityAuthority::of(
            &self.private_records_gate,
            access.receipt().auth(),
        )
        .await;
        self.companies_repository
            .update_contact_for_viewer(
                &access.team_id(),
                &access.contact_id()?,
                &super::contact_update::ContactFieldUpdate::NoCompany,
                access.include_hidden(),
                access.member_user(),
                authority.granted(),
            )
            .await
            .map_err(|error| authority.refusal(error))
            .inspect(|contact| self.record_changed(ChangedRecord::Contact(contact.id)))
    }

    #[tracing::instrument(skip_all, fields(team_id = %access.team_id()), err)]
    async fn crm_scope_precheck(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        domains: &[String],
        addresses: &[String],
    ) -> Result<CrmScopePrecheck, CrmError> {
        access.check_access(&self.companies_repository).await?;
        self.companies_repository
            .crm_scope_precheck_for_viewer(
                &access.team_id(),
                domains,
                addresses,
                access.member_user(),
            )
            .await
    }

    #[tracing::instrument(skip_all, err)]
    async fn list_contacts_for_soup(
        &self,
        user_id: &str,
        access: Option<&CrmTeamReceipt<MemberTeamRole>>,
        mut query: super::contact_listing::CrmContactListQuery,
    ) -> Result<Vec<super::contact_listing::CrmContactForSoup>, CrmError> {
        let scope = viewer_scope(user_id, access)?;
        query.limit = query.limit.clamp(1, query.listing.max_limit());
        self.companies_repository
            .list_contacts_for_soup(scope, user_id, &query)
            .await
    }

    #[tracing::instrument(skip(self, access), err)]
    async fn resolve_association(
        &self,
        user_id: &str,
        access: Option<&CrmTeamReceipt<MemberTeamRole>>,
        record: super::association::CrmAssociation,
    ) -> Result<super::association::CrmRecordAssociation, CrmError> {
        use super::association::CrmAssociation;
        let scope = viewer_scope(user_id, access)?;
        if record == CrmAssociation::Activity {
            return self.companies_repository.resolve_activity(scope).await;
        }
        self.companies_repository
            .resolve_association(scope, record)
            .await?
            .ok_or(match record {
                CrmAssociation::Company(_) => CrmError::CompanyNotFoundForTeam,
                CrmAssociation::Contact(_) => CrmError::ContactNotFoundForTeam,
                CrmAssociation::Activity => {
                    CrmError::InvalidRequest("activity scope unavailable".into())
                }
            })
    }

    #[tracing::instrument(skip(self, access, user_id), err)]
    async fn activity_property_edges(
        &self,
        user_id: &str,
        access: Option<&CrmTeamReceipt<MemberTeamRole>>,
        entity_types: &[properties_types::EntityType],
    ) -> Result<Vec<super::association::CrmActivityEdge>, CrmError> {
        let scope = viewer_scope(user_id, access)?;
        self.companies_repository
            .activity_property_edges(scope, entity_types)
            .await
    }

    #[tracing::instrument(skip(self, access, user_id, search), fields(searching = search.is_some()), err)]
    #[allow(clippy::too_many_arguments)]
    async fn list_companies_for_soup(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        user_id: &str,
        company_ids: &[uuid::Uuid],
        hidden: CrmCompanyHiddenFilter,
        search: Option<&str>,
        sort: CrmCompanyListSort,
        cursor: Option<CrmCompanySoupCursor>,
        limit: i64,
    ) -> Result<Vec<CrmCompanyForSoup>, CrmError> {
        match access.check_access(&self.companies_repository).await {
            Ok(()) => {}
            Err(CrmError::AccessDenied) => return Ok(vec![]),
            Err(error) => return Err(error),
        }
        let effective_hidden = match hidden {
            CrmCompanyHiddenFilter::VisibleOnly => CrmCompanyHiddenFilter::VisibleOnly,
            CrmCompanyHiddenFilter::HiddenOnly => {
                if !access.include_hidden() {
                    return Err(CrmError::AdminRoleRequired);
                }
                CrmCompanyHiddenFilter::HiddenOnly
            }
            CrmCompanyHiddenFilter::IncludeHidden => {
                // Match single-company REST reads (`get_company_for_team`):
                // admins/owners see archived companies on bounded exact-id
                // hydrations (`1..=MAX_EXACT_ID_INCLUDE_HIDDEN`); plain members,
                // empty-id browse lists, and oversized batches stay active-only.
                if !company_ids.is_empty()
                    && company_ids.len() <= crate::companies_repo::MAX_EXACT_ID_INCLUDE_HIDDEN
                    && access.include_hidden()
                {
                    CrmCompanyHiddenFilter::IncludeHidden
                } else {
                    CrmCompanyHiddenFilter::VisibleOnly
                }
            }
        };
        let team_id = access.team_id();
        let search = search.and_then(super::company_search::company_search_text);
        self.companies_repository
            .list_companies_for_soup_for_viewer(
                &team_id,
                user_id,
                access.member_user(),
                company_ids,
                effective_hidden,
                search.as_deref(),
                sort,
                cursor,
                limit,
            )
            .await
    }

    #[tracing::instrument(skip(self, access), err)]
    async fn list_contacts_for_company(
        &self,
        access: &CrmCompanyReceipt<ViewAccessLevel>,
    ) -> Result<Vec<CrmContact>, CrmError> {
        let team_id = access.team_id();
        let company_id = access.company_id()?;
        let include_hidden = access.include_hidden();
        self.companies_repository
            .list_contacts_for_company_for_viewer(
                &team_id,
                &company_id,
                include_hidden,
                access.member_user(),
            )
            .await
    }

    #[tracing::instrument(skip_all, err)]
    async fn list_company_contacts_page(
        &self,
        access: &CrmCompanyReceipt<ViewAccessLevel>,
        mut query: CrmCompanyContactsQuery,
    ) -> Result<CrmCompanyContactsPage, CrmError> {
        let team_id = access.team_id();
        let company_id = access.company_id()?;
        query.search = query.search.trim().to_owned();
        query.limit = query.limit.clamp(1, MAX_COMPANY_CONTACTS_PAGE);
        if query
            .cursor
            .as_ref()
            .is_some_and(|cursor| !cursor.continues(company_id, &query))
        {
            return Err(CrmError::InvalidRequest(
                "contacts cursor belongs to another list".into(),
            ));
        }
        self.companies_repository
            .list_company_contacts_page_for_viewer(
                &team_id,
                &company_id,
                access.include_hidden(),
                access.member_user(),
                &query,
            )
            .await
    }

    #[tracing::instrument(skip(self, access), err)]
    async fn get_contact_for_team(
        &self,
        access: &CrmContactReceipt<ViewAccessLevel>,
    ) -> Result<Option<CrmContactDetail>, CrmError> {
        let team_id = access.team_id();
        let contact_id = access.contact_id()?;
        let include_hidden = access.include_hidden();
        self.companies_repository
            .get_contact_detail_for_team_for_viewer(
                &team_id,
                &contact_id,
                include_hidden,
                access.member_user(),
            )
            .await
    }

    #[tracing::instrument(skip(self, access), err)]
    async fn search_contacts(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        query: &str,
        limit: u16,
    ) -> Result<Vec<CrmContact>, CrmError> {
        access.check_access(&self.companies_repository).await?;
        self.companies_repository
            .search_contacts_for_team_for_viewer(
                &access.team_id(),
                query.trim(),
                i64::from(limit.clamp(1, MAX_CONTACT_SEARCH_LIMIT)),
                access.include_hidden(),
                access.member_user(),
            )
            .await
    }

    #[tracing::instrument(skip_all, err)]
    async fn list_contacts_sharing_addresses(
        &self,
        access: &CrmContactReceipt<ViewAccessLevel>,
    ) -> Result<Vec<SharedAddressContact>, CrmError> {
        let contact_id = access.contact_id()?;
        self.companies_repository
            .list_contacts_sharing_addresses_for_viewer(
                &access.team_id(),
                &contact_id,
                MAX_SHARED_ADDRESS_CONTACTS,
                access.member_user(),
            )
            .await
    }

    /// Logs by cause rather than with `err`: callers look up whatever address
    /// they were given, so an invalid or ambiguous address is theirs to fix,
    /// while a storage failure stays at ERROR.
    #[tracing::instrument(skip_all, fields(team_id = %access.team_id()))]
    async fn get_contact_by_email(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        email: &str,
    ) -> Result<Option<CrmContact>, CrmError> {
        access.check_access(&self.companies_repository).await?;
        let email =
            normalize_contact_email(email).inspect_err(|error| tracing::info!(error = %error))?;
        self.companies_repository
            .get_contact_by_email_for_team(
                &access.team_id(),
                &email,
                access.include_hidden(),
                access.member_user(),
            )
            .await
            .inspect_err(|error| match error {
                CrmError::InvalidRequest(_) => tracing::info!(error = %error),
                _ => tracing::error!(error = %error),
            })
    }

    #[tracing::instrument(skip_all, fields(team_id = %access.team_id()), err)]
    async fn get_company_by_domain(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        domain: &str,
    ) -> Result<Option<CrmCompanyWithContacts>, CrmError> {
        access.check_access(&self.companies_repository).await?;
        let domain = normalize_company_domain(domain)?;
        self.companies_repository
            .get_company_by_domain_for_team(
                &access.team_id(),
                &domain,
                access.include_hidden(),
                access.member_user(),
            )
            .await
    }

    #[tracing::instrument(skip_all, fields(team_id = %access.team_id(), domain_count = domains.len()), err)]
    async fn resolve_visible_company_domains(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        domains: &[String],
    ) -> Result<std::collections::HashMap<String, uuid::Uuid>, CrmError> {
        access.check_access(&self.companies_repository).await?;
        let mut seen = std::collections::HashSet::with_capacity(domains.len());
        let mut normalized = Vec::with_capacity(domains.len());
        for domain in domains {
            if let Ok(clean) = normalize_company_domain(domain)
                && seen.insert(clean.clone())
            {
                normalized.push(clean);
            }
        }
        if normalized.is_empty() {
            return Ok(std::collections::HashMap::new());
        }
        self.companies_repository
            .find_visible_company_ids_by_domains(
                &access.team_id(),
                &normalized,
                access.member_user(),
            )
            .await
    }

    #[tracing::instrument(skip(self, access), err)]
    async fn get_company_for_team(
        &self,
        access: &CrmCompanyReceipt<ViewAccessLevel>,
        include_contacts: bool,
    ) -> Result<Option<CrmCompanyWithContacts>, CrmError> {
        let team_id = access.team_id();
        let company_id = access.company_id()?;
        let include_hidden = access.include_hidden();
        self.companies_repository
            .get_company_for_team_for_viewer(
                &team_id,
                &company_id,
                include_hidden,
                include_contacts,
                access.member_user(),
            )
            .await
    }

    #[tracing::instrument(
        name = "crm.preview_records",
        skip_all,
        fields(
            company_count = company_ids.len(),
            contact_count = contact_ids.len(),
            companies_found = tracing::field::Empty,
            contacts_found = tracing::field::Empty,
        ),
        err
    )]
    async fn preview_records(
        &self,
        user_id: &str,
        company_ids: &[uuid::Uuid],
        contact_ids: &[uuid::Uuid],
    ) -> Result<super::previews::CrmPreviews, CrmError> {
        use super::previews::{CrmPreviews, MAX_PREVIEW_IDS};

        if company_ids.len() > MAX_PREVIEW_IDS || contact_ids.len() > MAX_PREVIEW_IDS {
            return Err(CrmError::InvalidRequest(format!(
                "preview at most {MAX_PREVIEW_IDS} companies and {MAX_PREVIEW_IDS} contacts at once"
            )));
        }

        // One statement per kind, run together; a kind with no ids sends none.
        let companies = async {
            if company_ids.is_empty() {
                return Ok(Vec::new());
            }
            self.companies_repository
                .preview_companies(user_id, company_ids)
                .await
        };
        let contacts = async {
            if contact_ids.is_empty() {
                return Ok(Vec::new());
            }
            self.companies_repository
                .preview_contacts(user_id, contact_ids)
                .await
        };
        let (companies, contacts) = futures::try_join!(companies, contacts)?;

        let span = tracing::Span::current();
        span.record("companies_found", companies.len());
        span.record("contacts_found", contacts.len());
        Ok(CrmPreviews {
            companies,
            contacts,
        })
    }

    #[tracing::instrument(skip(self, access), err)]
    async fn get_team_settings(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
    ) -> Result<CrmTeamSettings, CrmError> {
        access.check_access(&self.companies_repository).await?;
        self.companies_repository
            .get_team_settings(&access.team_id())
            .await
    }

    #[tracing::instrument(skip_all, fields(team_id = %access.team_id(), visibility = ?contact.visibility, phones = contact.phones.len()), err)]
    async fn create_team_contact_with_request_id(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        contact: NewContact<'_>,
        request_id: Option<uuid::Uuid>,
    ) -> Result<CrmContact, CrmError> {
        self.create_team_contact_as(
            access,
            contact,
            manual_create_id(access.team_id(), "contact", request_id),
            None,
        )
        .await
    }

    #[tracing::instrument(skip_all, fields(team_id = %access.team_id()), err)]
    async fn create_contact_with_domain_company(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        name: &str,
        email: &str,
    ) -> Result<CrmContact, CrmError> {
        self.create_contact_with_domain_company_as(access, name, email)
            .await
    }

    async fn import_company(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        request: ImportRequest,
        name: &str,
        domain: Option<&str>,
    ) -> Result<ImportedRecord, CrmError> {
        self.import_company_as(access, request, name, domain).await
    }

    async fn import_contact(
        &self,
        parent: ImportContactParent<'_>,
        request: ImportRequest,
        name: &str,
        email: Option<&str>,
        completed: bool,
    ) -> Result<ImportedRecord, CrmError> {
        self.import_contact_as(parent, request, name, email, completed)
            .await
    }

    async fn imported_record(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        request: ImportRequest,
        kind: ImportRecordKind,
    ) -> Result<Option<ImportedRecord>, CrmError> {
        self.imported_record_as(access, request, kind).await
    }

    async fn replayed_record(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        request: ImportRequest,
        kind: ImportRecordKind,
    ) -> Result<Option<ImportedRecord>, CrmError> {
        self.replayed_record_as(access, request, kind).await
    }

    async fn imported_record_now(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        kind: ImportRecordKind,
        record_id: uuid::Uuid,
    ) -> Result<Option<uuid::Uuid>, CrmError> {
        self.imported_record_now_as(access, kind, record_id).await
    }

    async fn complete_import(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        request: ImportRequest,
    ) -> Result<(), CrmError> {
        self.complete_import_as(access, request).await
    }

    #[tracing::instrument(skip(self, access), err)]
    async fn list_blocked_domains(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
    ) -> Result<Vec<CrmBlockedDomain>, CrmError> {
        access.check_access(&self.companies_repository).await?;
        self.companies_repository
            .list_blocked_domains_for_viewer(&access.team_id(), access.member_user())
            .await
    }

    #[tracing::instrument(skip_all, fields(team_id = %access.team_id(), blocked), err)]
    async fn set_domain_blocked(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        domain: &str,
        blocked: bool,
    ) -> Result<String, CrmError> {
        access.check_access(&self.companies_repository).await?;
        if !access.has_admin_role() {
            return Err(CrmError::SettingsAdminRequired);
        }
        let domain = normalize_company_domain(domain)?;
        let team_id = access.team_id();
        if blocked {
            self.companies_repository
                .block_domain(&team_id, &domain)
                .await?;
        } else {
            self.companies_repository
                .unblock_domain_for_viewer(&team_id, &domain, access.member_user())
                .await?;
        }
        Ok(domain)
    }

    #[tracing::instrument(skip(self, access, patch), err)]
    async fn update_team_settings(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        mut patch: CrmTeamSettingsPatch,
    ) -> Result<CrmTeamSettings, CrmError> {
        access.check_access(&self.companies_repository).await?;
        // Members may manage team views; the governance fields require
        // admin/owner. Checked against the receipt's actual role, so the
        // service — not the caller — enforces the gate.
        let touches_governance = patch.edit_stages_role.is_some()
            || patch.move_closed_deals_role.is_some()
            || patch.delete_records_role.is_some()
            || patch.closed_stage_ids.is_some()
            || patch.exclude_personal_emails.is_some()
            || patch.default_currency.is_some();
        if touches_governance && !access.has_admin_role() {
            return Err(CrmError::SettingsAdminRequired);
        }

        if let Some(currency) = &mut patch.default_currency {
            let normalized = currency.trim().to_ascii_uppercase();
            if !crate::record_import::supports_currency(&normalized) {
                return Err(CrmError::InvalidRequest(
                    "unsupported default_currency".into(),
                ));
            }
            *currency = normalized;
        }

        // team_views is an opaque blob, but it must at least be an array
        // and stay within a sane size.
        if let Some(views) = &patch.team_views {
            if !views.is_array() {
                return Err(CrmError::InvalidRequest(
                    "team_views must be a JSON array".into(),
                ));
            }
            const MAX_TEAM_VIEWS_BYTES: usize = 256 * 1024;
            let serialized_len = serde_json::to_string(views)
                .map(|s| s.len())
                .unwrap_or(usize::MAX);
            if serialized_len > MAX_TEAM_VIEWS_BYTES {
                return Err(CrmError::InvalidRequest(
                    "team_views exceeds the maximum size".into(),
                ));
            }
        }
        const MAX_CLOSED_STAGE_IDS: usize = 200;
        if let Some(Some(ids)) = &patch.closed_stage_ids
            && ids.len() > MAX_CLOSED_STAGE_IDS
        {
            return Err(CrmError::InvalidRequest("too many closed stage ids".into()));
        }

        self.companies_repository
            .update_team_settings(&access.team_id(), &patch)
            .await
    }
}

/// No-op [`CrmService`] for binaries that need to satisfy the bound
/// but never call CRM. `list_companies_for_soup` returns empty; every
/// other method panics — swap for [`CrmServiceImpl`] if you actually
/// need CRM functionality.
#[derive(Clone, Debug)]
pub struct NoOpCrmService;

impl CrmService for NoOpCrmService {
    async fn phone_numbers_enabled(&self) -> Result<bool, CrmError> {
        Ok(false)
    }

    async fn set_contact_phones(
        &self,
        _: &crate::auth::CrmContactReceipt<entity_access_core::models::ViewAccessLevel>,
        _: &[String],
    ) -> Result<crate::model::CrmContact, crate::model::CrmError> {
        Err(crate::model::CrmError::CrmDisabledForTeam)
    }
    async fn append_contact_phones(
        &self,
        _: &crate::auth::CrmContactReceipt<entity_access_core::models::ViewAccessLevel>,
        _: &[String],
    ) -> Result<crate::model::CrmContact, crate::model::CrmError> {
        Err(crate::model::CrmError::CrmDisabledForTeam)
    }
    async fn import_contact_phones(
        &self,
        _: &crate::auth::CrmTeamReceipt<entity_access_core::models::MemberTeamRole>,
        _: &[(uuid::Uuid, phone_number::PhoneNumber)],
    ) -> Result<u64, crate::model::CrmError> {
        Err(crate::model::CrmError::CrmDisabledForTeam)
    }

    async fn current_member_authority(
        &self,
        _: &str,
    ) -> Result<Option<super::companies_repo::CrmMemberAuthority>, CrmError> {
        Ok(None)
    }

    async fn list_contacts_for_soup(
        &self,
        _user_id: &str,
        _access: Option<&CrmTeamReceipt<MemberTeamRole>>,
        _query: super::contact_listing::CrmContactListQuery,
    ) -> Result<Vec<super::contact_listing::CrmContactForSoup>, CrmError> {
        Ok(vec![])
    }

    async fn resolve_association(
        &self,
        _user_id: &str,
        _access: Option<&CrmTeamReceipt<MemberTeamRole>>,
        record: super::association::CrmAssociation,
    ) -> Result<super::association::CrmRecordAssociation, CrmError> {
        use super::association::CrmAssociation;
        Err(match record {
            CrmAssociation::Company(_) => CrmError::CompanyNotFoundForTeam,
            CrmAssociation::Contact(_) => CrmError::ContactNotFoundForTeam,
            CrmAssociation::Activity => {
                CrmError::InvalidRequest("activity scope unavailable".into())
            }
        })
    }

    async fn activity_property_edges(
        &self,
        _user_id: &str,
        _access: Option<&CrmTeamReceipt<MemberTeamRole>>,
        _entity_types: &[properties_types::EntityType],
    ) -> Result<Vec<super::association::CrmActivityEdge>, CrmError> {
        Err(CrmError::InvalidRequest(
            "activity scope unavailable".into(),
        ))
    }

    async fn populate_contact(
        &self,
        _team_id: &uuid::Uuid,
        _link_id: &uuid::Uuid,
        _user_email: &str,
        _email: &str,
        _name: Option<&str>,
        _first_at: DateTime<Utc>,
        _last_at: DateTime<Utc>,
        _is_sent: bool,
    ) -> Result<(), CrmError> {
        unimplemented!("NoOpCrmService.populate_contact")
    }

    async fn depopulate_contact(
        &self,
        _team_id: &uuid::Uuid,
        _link_id: &uuid::Uuid,
        _email: &str,
    ) -> Result<DepopulateContactOutcome, CrmError> {
        unimplemented!("NoOpCrmService.depopulate_contact")
    }

    async fn has_depopulate_target(
        &self,
        _team_id: &uuid::Uuid,
        _email: &str,
    ) -> Result<bool, CrmError> {
        unimplemented!("NoOpCrmService.has_depopulate_target")
    }

    async fn link_contact_pairs_with_sources(
        &self,
        _pairs: &[(uuid::Uuid, String)],
    ) -> Result<Vec<(uuid::Uuid, String)>, CrmError> {
        unimplemented!("NoOpCrmService.link_contact_pairs_with_sources")
    }

    async fn depopulate_link_in_team(
        &self,
        _team_id: &uuid::Uuid,
        _link_id: &uuid::Uuid,
    ) -> Result<(), CrmError> {
        unimplemented!("NoOpCrmService.depopulate_link_in_team")
    }

    async fn get_team_id_for_user(&self, _macro_id: &str) -> Result<Option<uuid::Uuid>, CrmError> {
        unimplemented!("NoOpCrmService.get_team_id_for_user")
    }

    async fn create_company_with_request_id(
        &self,
        _access: &CrmTeamReceipt<MemberTeamRole>,
        _company: NewCompany<'_>,
        _id: Option<uuid::Uuid>,
    ) -> Result<CrmCompanyWithContacts, CrmError> {
        unimplemented!("NoOpCrmService.create_company")
    }

    async fn create_contact_with_request_id(
        &self,
        _access: &CrmCompanyReceipt<ViewAccessLevel>,
        _contact: NewContact<'_>,
        _id: Option<uuid::Uuid>,
    ) -> Result<CrmContact, CrmError> {
        unimplemented!("NoOpCrmService.create_contact")
    }

    async fn set_email_sync(
        &self,
        _access: &CrmCompanyReceipt<EditAccessLevel>,
        _email_sync: bool,
    ) -> Result<(), CrmError> {
        unimplemented!("NoOpCrmService.set_email_sync")
    }

    async fn set_company_hidden(
        &self,
        _access: &CrmCompanyReceipt<EditAccessLevel>,
        _hidden: bool,
    ) -> Result<(), CrmError> {
        unimplemented!("NoOpCrmService.set_company_hidden")
    }

    async fn set_company_name(
        &self,
        _access: &CrmCompanyReceipt<ViewAccessLevel>,
        _name: &str,
    ) -> Result<(), CrmError> {
        unimplemented!("NoOpCrmService.set_company_name")
    }

    async fn set_company_logo(
        &self,
        _: &CrmCompanyReceipt<ViewAccessLevel>,
        _: crate::company_logo::CompanyLogoUpdate,
    ) -> Result<(), CrmError> {
        unimplemented!("NoOpCrmService.set_company_logo")
    }

    async fn set_contact_hidden(
        &self,
        _access: &CrmContactReceipt<EditAccessLevel>,
        _hidden: bool,
    ) -> Result<(), CrmError> {
        unimplemented!("NoOpCrmService.set_contact_hidden")
    }

    async fn set_contact_name(
        &self,
        _access: &CrmContactReceipt<ViewAccessLevel>,
        _name: &str,
    ) -> Result<(), CrmError> {
        unimplemented!("NoOpCrmService.set_contact_name")
    }

    async fn set_contact_linkedin(
        &self,
        _access: &CrmContactReceipt<ViewAccessLevel>,
        _url: Option<&str>,
    ) -> Result<CrmContact, CrmError> {
        Err(CrmError::CrmDisabledForTeam)
    }

    async fn set_contact_role(
        &self,
        _access: &CrmContactReceipt<ViewAccessLevel>,
        _role: Option<&str>,
    ) -> Result<CrmContact, CrmError> {
        Err(CrmError::CrmDisabledForTeam)
    }

    async fn set_contact_email(
        &self,
        _access: &CrmContactReceipt<EditAccessLevel>,
        _email: &str,
    ) -> Result<CrmContact, CrmError> {
        Err(CrmError::CrmDisabledForTeam)
    }

    async fn set_contact_company(
        &self,
        _access: &CrmContactReceipt<EditAccessLevel>,
        _company_id: uuid::Uuid,
    ) -> Result<CrmContact, CrmError> {
        Err(CrmError::CrmDisabledForTeam)
    }

    async fn add_contact_email(
        &self,
        _access: &CrmContactReceipt<EditAccessLevel>,
        _email: &str,
    ) -> Result<CrmContact, CrmError> {
        Err(CrmError::CrmDisabledForTeam)
    }

    async fn remove_contact_email(
        &self,
        _access: &CrmContactReceipt<EditAccessLevel>,
        _email: &str,
    ) -> Result<CrmContact, CrmError> {
        Err(CrmError::CrmDisabledForTeam)
    }

    async fn add_company_domain(
        &self,
        _access: &CrmCompanyReceipt<EditAccessLevel>,
        _domain: &str,
    ) -> Result<CrmCompanyWithContacts, CrmError> {
        Err(CrmError::CrmDisabledForTeam)
    }

    async fn remove_company_domain(
        &self,
        _access: &CrmCompanyReceipt<EditAccessLevel>,
        _domain: &str,
    ) -> Result<CrmCompanyWithContacts, CrmError> {
        Err(CrmError::CrmDisabledForTeam)
    }

    async fn unlink_contact_company(
        &self,
        _access: &CrmContactReceipt<EditAccessLevel>,
    ) -> Result<CrmContact, CrmError> {
        Err(CrmError::CrmDisabledForTeam)
    }

    async fn crm_scope_precheck(
        &self,
        _access: &CrmTeamReceipt<MemberTeamRole>,
        _domains: &[String],
        _addresses: &[String],
    ) -> Result<CrmScopePrecheck, CrmError> {
        unimplemented!("NoOpCrmService.crm_scope_precheck")
    }

    #[allow(clippy::too_many_arguments)]
    async fn list_companies_for_soup(
        &self,
        _access: &CrmTeamReceipt<MemberTeamRole>,
        _user_id: &str,
        _company_ids: &[uuid::Uuid],
        _hidden: CrmCompanyHiddenFilter,
        _search: Option<&str>,
        _sort: CrmCompanyListSort,
        _cursor: Option<CrmCompanySoupCursor>,
        _limit: i64,
    ) -> Result<Vec<CrmCompanyForSoup>, CrmError> {
        Ok(Vec::new())
    }

    async fn list_contacts_for_company(
        &self,
        _access: &CrmCompanyReceipt<ViewAccessLevel>,
    ) -> Result<Vec<CrmContact>, CrmError> {
        Ok(Vec::new())
    }

    async fn list_company_contacts_page(
        &self,
        _access: &CrmCompanyReceipt<ViewAccessLevel>,
        _query: CrmCompanyContactsQuery,
    ) -> Result<CrmCompanyContactsPage, CrmError> {
        Ok(CrmCompanyContactsPage {
            contacts: Vec::new(),
            next_cursor: None,
        })
    }

    async fn get_contact_for_team(
        &self,
        _access: &CrmContactReceipt<ViewAccessLevel>,
    ) -> Result<Option<CrmContactDetail>, CrmError> {
        Ok(None)
    }

    async fn search_contacts(
        &self,
        _access: &CrmTeamReceipt<MemberTeamRole>,
        _query: &str,
        _limit: u16,
    ) -> Result<Vec<CrmContact>, CrmError> {
        Ok(Vec::new())
    }

    async fn list_contacts_sharing_addresses(
        &self,
        _access: &CrmContactReceipt<ViewAccessLevel>,
    ) -> Result<Vec<SharedAddressContact>, CrmError> {
        Ok(Vec::new())
    }

    async fn get_company_by_domain(
        &self,
        _access: &CrmTeamReceipt<MemberTeamRole>,
        _domain: &str,
    ) -> Result<Option<CrmCompanyWithContacts>, CrmError> {
        Ok(None)
    }

    async fn resolve_visible_company_domains(
        &self,
        _access: &CrmTeamReceipt<MemberTeamRole>,
        _domains: &[String],
    ) -> Result<std::collections::HashMap<String, uuid::Uuid>, CrmError> {
        Ok(std::collections::HashMap::new())
    }

    async fn get_contact_by_email(
        &self,
        _access: &CrmTeamReceipt<MemberTeamRole>,
        _email: &str,
    ) -> Result<Option<CrmContact>, CrmError> {
        Ok(None)
    }

    async fn get_company_for_team(
        &self,
        _access: &CrmCompanyReceipt<ViewAccessLevel>,
        _include_contacts: bool,
    ) -> Result<Option<CrmCompanyWithContacts>, CrmError> {
        Ok(None)
    }

    async fn preview_records(
        &self,
        _user_id: &str,
        _company_ids: &[uuid::Uuid],
        _contact_ids: &[uuid::Uuid],
    ) -> Result<super::previews::CrmPreviews, CrmError> {
        Ok(super::previews::CrmPreviews::default())
    }

    async fn get_team_settings(
        &self,
        _access: &CrmTeamReceipt<MemberTeamRole>,
    ) -> Result<CrmTeamSettings, CrmError> {
        unimplemented!("NoOpCrmService.get_team_settings")
    }

    async fn update_team_settings(
        &self,
        _access: &CrmTeamReceipt<MemberTeamRole>,
        _patch: CrmTeamSettingsPatch,
    ) -> Result<CrmTeamSettings, CrmError> {
        unimplemented!("NoOpCrmService.update_team_settings")
    }

    async fn create_team_contact_with_request_id(
        &self,
        _access: &CrmTeamReceipt<MemberTeamRole>,
        _contact: NewContact<'_>,
        _id: Option<uuid::Uuid>,
    ) -> Result<CrmContact, CrmError> {
        unimplemented!("NoOpCrmService.create_team_contact")
    }

    async fn create_contact_with_domain_company(
        &self,
        _access: &CrmTeamReceipt<MemberTeamRole>,
        _name: &str,
        _email: &str,
    ) -> Result<CrmContact, CrmError> {
        Err(CrmError::InvalidRequest(
            "atomic company-and-contact creation is unsupported".into(),
        ))
    }

    async fn list_blocked_domains(
        &self,
        _access: &CrmTeamReceipt<MemberTeamRole>,
    ) -> Result<Vec<CrmBlockedDomain>, CrmError> {
        unimplemented!("NoOpCrmService.list_blocked_domains")
    }

    async fn set_domain_blocked(
        &self,
        _access: &CrmTeamReceipt<MemberTeamRole>,
        _domain: &str,
        _blocked: bool,
    ) -> Result<String, CrmError> {
        unimplemented!("NoOpCrmService.set_domain_blocked")
    }
}
