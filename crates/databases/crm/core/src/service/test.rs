//! Service-level policy tests for team CRM settings: members may write
//! the views fields, governance fields require admin/owner. The repo is
//! a stub so only the service's policy layer is under test.

use super::*;
use crate::contact_listing::{
    CrmContactListQuery, CrmContactListScope, CrmContactListing, MAX_CONTACT_SYNC_CHUNK,
};
use crate::email_policy_api::EmailPolicyActor;
use crate::email_privacy::{
    EmailBlockScope, EmailContributionMailbox, EmailPrivacyChange, EmailPrivacyRepository,
    EmailPrivacyService, EmailPrivacySettings,
};
use crate::model::CrmPermissionRole;
use entity_access_core::models::{
    BotId, BotReceiptScope, Entity, EntityAccessReceipt, EntityPermission, EntityType, TeamRole,
};
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use serde_json::json;
use std::sync::{Arc, Mutex};

/// Stub [`CompaniesRepository`]: the two settings methods behave like an
/// empty store; everything else panics.
#[derive(Clone, Default)]
struct StubRepo {
    privacy_changes: Arc<Mutex<Vec<(uuid::Uuid, String, EmailPrivacyChange)>>>,
    contact_calls: Arc<Mutex<Vec<ContactListCall>>>,
    company_searches: Arc<Mutex<Vec<Option<String>>>>,
    company_hidden_filters: Arc<Mutex<Vec<CrmCompanyHiddenFilter>>>,
    association_calls: Arc<Mutex<Vec<Option<(uuid::Uuid, bool)>>>>,
    association: Option<crate::association::CrmRecordAssociation>,
    created_contact_emails: Arc<Mutex<Vec<String>>>,
    /// What each manual create asked storage for.
    creates: Arc<Mutex<Vec<StoredCreate>>>,
    contact_detail_calls: Arc<Mutex<Vec<(uuid::Uuid, uuid::Uuid, bool)>>>,
    linkedin_writes: Arc<Mutex<Vec<Option<String>>>>,
    role_writes: Arc<Mutex<Vec<Option<String>>>>,
    logo_writes: Arc<Mutex<Vec<Option<uuid::Uuid>>>>,
    logo_access_denied: Arc<std::sync::atomic::AtomicBool>,
    admit_contribution: bool,
    populated_emails: Arc<Mutex<Vec<String>>>,
    /// The people `list_contacts_for_company` and the visible Team list
    /// answer with.
    company_people: Vec<uuid::Uuid>,
    /// The people the company's Archived Team list answers with.
    archived_company_people: Vec<uuid::Uuid>,
    /// Private people at the company, with their owners, that an archive or
    /// restore reaches.
    company_private_people: Vec<(uuid::Uuid, String)>,
    hidden_write_fails: Arc<std::sync::atomic::AtomicBool>,
    told: Arc<Mutex<Vec<Told>>>,
    /// Whether each contact update could change the person's visibility.
    contact_updates_may_change_visibility: Arc<Mutex<Vec<bool>>>,
    /// Contact updates succeed instead of finding no one.
    contact_updates_succeed: bool,
    /// Contact updates change the person's visibility, so the store refuses
    /// them without the authority to.
    contact_updates_change_visibility: bool,
    /// A company, or a person under one, is created instead of the company
    /// not being found.
    creates_succeed: bool,
}

/// A manual create as storage received it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct StoredCreate {
    private: bool,
    role: Option<String>,
    linkedin_url: Option<String>,
    phones: Vec<String>,
}

impl StoredCreate {
    fn of(options: &crate::companies_repo::ManualCreateOptions<'_>) -> Self {
        Self {
            private: options.private,
            role: options.contact.role.clone(),
            linkedin_url: options.contact.linkedin_url.clone(),
            phones: options
                .contact
                .phones
                .iter()
                .map(ToString::to_string)
                .collect(),
        }
    }

    fn team() -> Self {
        Self {
            private: false,
            role: None,
            linkedin_url: None,
            phones: vec![],
        }
    }
}

/// What reached the record-change port, and archive writes, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Told {
    Changed(crate::record_changes::ChangedRecord),
    ReadViewers(Vec<crate::record_changes::ChangedRecord>),
    WroteHidden(bool),
    VisibilityChanged(
        Vec<crate::record_changes::ChangedRecord>,
        Vec<crate::record_changes::RecordViewers>,
    ),
    CompanyVisibilityChanged(uuid::Uuid, Vec<uuid::Uuid>, Vec<MacroUserIdStr<'static>>),
}

impl StubRepo {
    fn write_hidden(&self, hidden: bool) -> Result<(), CrmError> {
        if self
            .hidden_write_fails
            .load(std::sync::atomic::Ordering::SeqCst)
        {
            return Err(CrmError::ContactNotFoundForTeam);
        }
        self.told.lock().unwrap().push(Told::WroteHidden(hidden));
        Ok(())
    }
}

fn bare_contact(id: uuid::Uuid, company_id: Option<uuid::Uuid>) -> CrmContact {
    let now = chrono::Utc::now();
    CrmContact {
        phones: vec![],
        id,
        company_id,
        email: None,
        name: None,
        linkedin_url: None,
        role: None,
        hidden: false,
        first_interaction: now,
        last_interaction: now,
        created_at: now,
        updated_at: now,
        emails: Vec::new(),
        company_domain_emails: Vec::new(),
    }
}

impl EmailPrivacyRepository for StubRepo {
    async fn email_consent(
        &self,
        _: uuid::Uuid,
        _: &str,
        _: Option<uuid::Uuid>,
    ) -> Result<crate::email_privacy::EmailContributionConsent, CrmError> {
        panic!("unexpected email_consent call")
    }

    async fn excluded_email_threads(
        &self,
        _: uuid::Uuid,
        _: &str,
        _: Option<uuid::Uuid>,
        _: Option<uuid::Uuid>,
    ) -> Result<crate::email_privacy::ExcludedEmailThreads, CrmError> {
        panic!("unexpected excluded_email_threads call")
    }

    async fn contribution_mailbox(
        &self,
        _: uuid::Uuid,
        _: &str,
    ) -> Result<Option<EmailContributionMailbox>, CrmError> {
        Ok(None)
    }

    async fn may_contribute_contact(
        &self,
        _: uuid::Uuid,
        _: uuid::Uuid,
        _: &str,
    ) -> Result<bool, CrmError> {
        Ok(self.admit_contribution)
    }

    async fn email_privacy(
        &self,
        _: uuid::Uuid,
        _: &str,
    ) -> Result<EmailPrivacySettings, CrmError> {
        Ok(EmailPrivacySettings {
            mailbox_link_id: None,
            enabled: false,
            mailbox_email: None,
            team_domains: vec![],
            personal_domains: vec![],
            team_domain_warnings: Default::default(),
            personal_domain_warnings: Default::default(),
            archived_team_domains: [("archived.example.com".to_owned(), uuid::Uuid::nil())].into(),
            can_remove_team_domains: false,
            multi_inbox_available: false,
            mailboxes: vec![],
            shared_inboxes: vec![],
        })
    }

    async fn change_email_privacy(
        &self,
        team: uuid::Uuid,
        user: &str,
        _: &crate::email_policy_api::EmailPolicyActor,
        change: EmailPrivacyChange,
    ) -> Result<(), CrmError> {
        self.privacy_changes
            .lock()
            .unwrap()
            .push((team, user.to_owned(), change));
        Ok(())
    }
}

#[derive(Debug, PartialEq)]
struct ContactListCall {
    viewer_id: String,
    team: Option<(uuid::Uuid, bool)>,
    limit: u16,
}

impl CompaniesRepository for StubRepo {
    async fn live_contact_interactions(
        &self,
        _: uuid::Uuid,
        _: uuid::Uuid,
        _: &str,
    ) -> Result<Option<crate::email_policy_work::EmailPolicyInteraction>, CrmError> {
        if self.admit_contribution {
            return Ok(Some(crate::email_policy_work::EmailPolicyInteraction {
                first_at: Utc::now(),
                last_at: Utc::now(),
                is_sent: true,
            }));
        }
        unimplemented!()
    }

    async fn current_member_authority(
        &self,
        _: &str,
    ) -> Result<Option<crate::companies_repo::CrmMemberAuthority>, CrmError> {
        Ok(None)
    }

    async fn list_contacts_for_soup(
        &self,
        scope: CrmContactListScope<'_>,
        viewer_id: &str,
        query: &CrmContactListQuery,
    ) -> Result<Vec<crate::contact_listing::CrmContactForSoup>, CrmError> {
        let team = match scope {
            CrmContactListScope::Viewer(viewer) => {
                assert_eq!(viewer, viewer_id);
                None
            }
            CrmContactListScope::Team {
                team_id,
                include_hidden,
            } => Some((team_id, include_hidden)),
        };
        self.contact_calls.lock().unwrap().push(ContactListCall {
            viewer_id: viewer_id.to_string(),
            team,
            limit: query.limit,
        });
        Ok(vec![])
    }

    async fn resolve_activity(
        &self,
        scope: CrmContactListScope<'_>,
    ) -> Result<crate::association::CrmRecordAssociation, CrmError> {
        self.resolve_association(scope, crate::association::CrmAssociation::Activity)
            .await
            .map(Option::unwrap_or_default)
    }

    async fn preview_companies(
        &self,
        _viewer_id: &str,
        _company_ids: &[uuid::Uuid],
    ) -> Result<Vec<crate::previews::CrmCompanyPreview>, CrmError> {
        unimplemented!()
    }

    async fn preview_contacts(
        &self,
        _viewer_id: &str,
        _contact_ids: &[uuid::Uuid],
    ) -> Result<Vec<crate::previews::CrmContactPreview>, CrmError> {
        unimplemented!()
    }

    async fn activity_property_edges(
        &self,
        scope: CrmContactListScope<'_>,
        _entity_types: &[properties_types::EntityType],
    ) -> Result<Vec<crate::association::CrmActivityEdge>, CrmError> {
        self.resolve_activity(scope).await.map(|_| Vec::new())
    }

    async fn resolve_association(
        &self,
        scope: CrmContactListScope<'_>,
        _record: crate::association::CrmAssociation,
    ) -> Result<Option<crate::association::CrmRecordAssociation>, CrmError> {
        self.association_calls.lock().unwrap().push(match scope {
            CrmContactListScope::Viewer(_) => None,
            CrmContactListScope::Team {
                team_id,
                include_hidden,
            } => Some((team_id, include_hidden)),
        });
        Ok(self.association.clone())
    }

    async fn populate_contact(
        &self,
        _team_id: &uuid::Uuid,
        _link_id: &uuid::Uuid,
        _domain: &str,
        email: &str,
        _name: Option<&str>,
        _first_at: DateTime<Utc>,
        _last_at: DateTime<Utc>,
        _is_sent: bool,
    ) -> Result<(), CrmError> {
        if self.admit_contribution {
            self.populated_emails.lock().unwrap().push(email.to_owned());
            return Ok(());
        }
        unimplemented!()
    }

    async fn create_company_for_team_with_id(
        &self,
        team_id: &uuid::Uuid,
        _domain: Option<&str>,
        name: &str,
        now: DateTime<Utc>,
        options: crate::companies_repo::ManualCreateOptions<'_>,
    ) -> Result<CrmCompanyWithContacts, CrmError> {
        self.creates
            .lock()
            .unwrap()
            .push(StoredCreate::of(&options));
        if !self.creates_succeed {
            return Err(CrmError::CompanyNotFoundForTeam);
        }
        Ok(CrmCompanyWithContacts {
            company: crate::model::CrmCompany {
                id: options.id.unwrap_or_else(uuid::Uuid::now_v7),
                team_id: *team_id,
                email_sync: true,
                hidden: false,
                created_at: now,
                updated_at: now,
                domains: Vec::new(),
            },
            name: Some(name.to_owned()),
            description: None,
            icon_url: None,
            custom_logo_file_id: None,
            contacts: Vec::new(),
            email_blocked: false,
            private: options.private,
        })
    }

    async fn create_contact_for_company_with_id(
        &self,
        target: crate::companies_repo::ContactCompanyTarget,
        email: Option<&str>,
        _name: &str,
        _now: DateTime<Utc>,
        options: crate::companies_repo::ManualCreateOptions<'_>,
    ) -> Result<CrmContact, CrmError> {
        self.created_contact_emails
            .lock()
            .unwrap()
            .push(format!("{email:?}"));
        self.creates
            .lock()
            .unwrap()
            .push(StoredCreate::of(&options));
        if !self.creates_succeed {
            return Err(CrmError::CompanyNotFoundForTeam);
        }
        Ok(bare_contact(
            options.id.unwrap_or_else(uuid::Uuid::now_v7),
            Some(target.company_id),
        ))
    }

    async fn create_contact_with_domain_company(
        &self,
        _team_id: &uuid::Uuid,
        _contact: crate::companies_repo::NewDomainContact<'_>,
    ) -> Result<(CrmContact, bool), CrmError> {
        unimplemented!()
    }

    async fn reserve_import_request(
        &self,
        _request: &crate::import_requests::ImportRequest,
        _kind: crate::import_requests::ImportRecordKind,
    ) -> Result<crate::import_requests::ImportReceipt, CrmError> {
        unimplemented!()
    }

    async fn read_import_request(
        &self,
        _request: &crate::import_requests::ImportRequest,
        _kind: crate::import_requests::ImportRecordKind,
    ) -> Result<Option<crate::import_requests::ImportReceipt>, CrmError> {
        unimplemented!()
    }

    async fn complete_import_request(
        &self,
        _request: &crate::import_requests::ImportRequest,
        _member: Option<&str>,
    ) -> Result<(), CrmError> {
        unimplemented!()
    }

    async fn import_record_now_for_viewer(
        &self,
        _team_id: &uuid::Uuid,
        _kind: crate::import_requests::ImportRecordKind,
        _record_id: &uuid::Uuid,
        _actor: Option<&str>,
    ) -> Result<Option<uuid::Uuid>, CrmError> {
        unimplemented!()
    }

    async fn populate_unfiled_contact(
        &self,
        _team_id: &uuid::Uuid,
        _link_id: &uuid::Uuid,
        _domain: &str,
        email: &str,
        _name: Option<&str>,
    ) -> Result<(), CrmError> {
        if self.admit_contribution {
            self.populated_emails.lock().unwrap().push(email.to_owned());
            return Ok(());
        }
        unimplemented!()
    }

    async fn create_contact_for_team_with_id(
        &self,
        _team_id: &uuid::Uuid,
        _email: Option<&str>,
        _name: &str,
        _now: DateTime<Utc>,
        _options: crate::companies_repo::ManualCreateOptions<'_>,
    ) -> Result<CrmContact, CrmError> {
        unimplemented!()
    }

    async fn create_contact_for_email_domain_with_id(
        &self,
        _team_id: &uuid::Uuid,
        _email: &str,
        _name: &str,
        _now: DateTime<Utc>,
        _options: crate::companies_repo::ManualCreateOptions<'_>,
    ) -> Result<CrmContact, CrmError> {
        unimplemented!()
    }

    async fn list_blocked_domains_for_viewer(
        &self,
        _team_id: &uuid::Uuid,
        _actor: Option<&str>,
    ) -> Result<Vec<crate::model::CrmBlockedDomain>, CrmError> {
        unimplemented!()
    }

    async fn block_domain(&self, _team_id: &uuid::Uuid, _domain: &str) -> Result<(), CrmError> {
        unimplemented!()
    }

    async fn unblock_domain_for_viewer(
        &self,
        _team_id: &uuid::Uuid,
        _domain: &str,
        _actor: Option<&str>,
    ) -> Result<(), CrmError> {
        unimplemented!()
    }

    async fn lookup_domain_metadata(
        &self,
        _domain: &str,
    ) -> Result<Option<crate::model::DomainMetadata>, CrmError> {
        if self.admit_contribution {
            return Ok(Some(crate::model::DomainMetadata::default()));
        }
        unimplemented!()
    }

    async fn upsert_domain_metadata(
        &self,
        _domain: &str,
        _metadata: &crate::model::DomainMetadata,
    ) -> Result<(), CrmError> {
        unimplemented!()
    }

    async fn insert_pending_domain(&self, _domain: &str) -> Result<(), CrmError> {
        unimplemented!()
    }

    async fn claim_pending_domains(
        &self,
        _limit: i64,
        _max_attempts: i16,
        _attempted_before: DateTime<Utc>,
    ) -> Result<Vec<String>, CrmError> {
        unimplemented!()
    }

    async fn depopulate_contact(
        &self,
        _team_id: &uuid::Uuid,
        _link_id: &uuid::Uuid,
        _domain: &str,
        _email: &str,
    ) -> Result<DepopulateContactOutcome, CrmError> {
        unimplemented!()
    }

    async fn has_depopulate_target(
        &self,
        _team_id: &uuid::Uuid,
        _domain: &str,
        _email: &str,
    ) -> Result<bool, CrmError> {
        unimplemented!()
    }

    async fn link_contact_pairs_with_sources(
        &self,
        _pairs: &[(uuid::Uuid, String)],
    ) -> Result<Vec<(uuid::Uuid, String)>, CrmError> {
        unimplemented!()
    }

    async fn depopulate_link_in_team(
        &self,
        _team_id: &uuid::Uuid,
        _link_id: &uuid::Uuid,
    ) -> Result<(), CrmError> {
        unimplemented!()
    }

    async fn get_team_id_for_user(&self, _macro_id: &str) -> Result<Option<uuid::Uuid>, CrmError> {
        unimplemented!()
    }

    async fn set_email_sync_for_viewer(
        &self,
        _team_id: &uuid::Uuid,
        _company_id: &uuid::Uuid,
        _email_sync: bool,
        _actor: Option<&str>,
    ) -> Result<(), CrmError> {
        Ok(())
    }

    async fn set_company_hidden_for_viewer(
        &self,
        _team_id: &uuid::Uuid,
        _company_id: &uuid::Uuid,
        hidden: bool,
        _actor: Option<&str>,
    ) -> Result<crate::companies_repo::CompanyHiddenPeople, CrmError> {
        self.write_hidden(hidden)?;
        Ok(crate::companies_repo::CompanyHiddenPeople {
            team: self
                .company_people
                .iter()
                .chain(&self.archived_company_people)
                .copied()
                .collect(),
            private: self.company_private_people.clone(),
        })
    }

    async fn set_company_custom_logo(
        &self,
        _: &uuid::Uuid,
        _: &uuid::Uuid,
        file_id: Option<uuid::Uuid>,
        _: &str,
        _: bool,
    ) -> Result<(), CrmError> {
        self.logo_writes.lock().unwrap().push(file_id);
        Ok(())
    }

    async fn set_company_custom_name_for_viewer(
        &self,
        _team_id: &uuid::Uuid,
        _company_id: &uuid::Uuid,
        _name: &str,
        _include_hidden: bool,
        _actor: Option<&str>,
    ) -> Result<(), CrmError> {
        unimplemented!()
    }

    async fn set_contact_name_for_viewer(
        &self,
        _team_id: &uuid::Uuid,
        _contact_id: &uuid::Uuid,
        _name: &str,
        _include_hidden: bool,
        _actor: Option<&str>,
    ) -> Result<(), CrmError> {
        unimplemented!()
    }

    async fn set_contact_linkedin_for_viewer(
        &self,
        _team_id: &uuid::Uuid,
        _contact_id: &uuid::Uuid,
        linkedin_url: Option<&str>,
        _include_hidden: bool,
        _actor: Option<&str>,
    ) -> Result<(), CrmError> {
        self.linkedin_writes
            .lock()
            .unwrap()
            .push(linkedin_url.map(str::to_owned));
        Ok(())
    }

    async fn set_contact_role_for_viewer(
        &self,
        _team_id: &uuid::Uuid,
        _contact_id: &uuid::Uuid,
        role: Option<&str>,
        _include_hidden: bool,
        _actor: Option<&str>,
    ) -> Result<(), CrmError> {
        self.role_writes
            .lock()
            .unwrap()
            .push(role.map(str::to_owned));
        Ok(())
    }

    async fn update_contact_for_viewer(
        &self,
        _team_id: &uuid::Uuid,
        contact_id: &uuid::Uuid,
        _update: &crate::contact_update::ContactFieldUpdate,
        _include_hidden: bool,
        _actor: Option<&str>,
        may_change_visibility: bool,
    ) -> Result<CrmContact, CrmError> {
        self.contact_updates_may_change_visibility
            .lock()
            .unwrap()
            .push(may_change_visibility);
        if self.contact_updates_change_visibility && !may_change_visibility {
            Err(CrmError::PrivateRecordsUnavailable)
        } else if self.contact_updates_succeed {
            Ok(bare_contact(*contact_id, None))
        } else {
            Err(CrmError::ContactNotFoundForTeam)
        }
    }

    async fn update_company_domains(
        &self,
        _team_id: &uuid::Uuid,
        _company_id: &uuid::Uuid,
        _update: &crate::company_domains::CompanyDomainUpdate,
        _editor: crate::company_domains::CompanyDomainEditor,
        _actor: Option<&str>,
    ) -> Result<CrmCompanyWithContacts, CrmError> {
        Err(CrmError::CompanyNotFoundForTeam)
    }

    async fn set_contact_hidden_for_viewer(
        &self,
        _team_id: &uuid::Uuid,
        _contact_id: &uuid::Uuid,
        hidden: bool,
        _actor: Option<&str>,
    ) -> Result<(), CrmError> {
        self.write_hidden(hidden)
    }

    async fn crm_scope_precheck_for_viewer(
        &self,
        _team_id: &uuid::Uuid,
        _domains: &[String],
        _addresses: &[String],
        _actor: Option<&str>,
    ) -> Result<CrmScopePrecheck, CrmError> {
        unimplemented!()
    }

    #[allow(clippy::too_many_arguments)]
    async fn list_companies_for_soup_for_viewer(
        &self,
        _team_id: &uuid::Uuid,
        _user_id: &str,
        _actor: Option<&str>,
        _company_ids: &[uuid::Uuid],
        hidden: CrmCompanyHiddenFilter,
        search: Option<&str>,
        _sort: CrmCompanyListSort,
        _cursor: Option<CrmCompanySoupCursor>,
        _limit: i64,
    ) -> Result<Vec<CrmCompanyForSoup>, CrmError> {
        self.company_searches
            .lock()
            .unwrap()
            .push(search.map(str::to_owned));
        self.company_hidden_filters.lock().unwrap().push(hidden);
        Ok(vec![])
    }

    async fn list_contacts_for_company_for_viewer(
        &self,
        _team_id: &uuid::Uuid,
        company_id: &uuid::Uuid,
        _include_hidden: bool,
        _actor: Option<&str>,
    ) -> Result<Vec<CrmContact>, CrmError> {
        Ok(self
            .company_people
            .iter()
            .map(|id| bare_contact(*id, Some(*company_id)))
            .collect())
    }

    async fn list_company_contacts_page_for_viewer(
        &self,
        _team_id: &uuid::Uuid,
        company_id: &uuid::Uuid,
        _include_hidden: bool,
        _actor: Option<&str>,
        query: &CrmCompanyContactsQuery,
    ) -> Result<CrmCompanyContactsPage, CrmError> {
        let people = if query.archived {
            &self.archived_company_people
        } else {
            &self.company_people
        };
        let contacts = people
            .iter()
            .take(usize::try_from(query.limit).unwrap())
            .map(|id| bare_contact(*id, Some(*company_id)))
            .collect();
        Ok(CrmCompanyContactsPage {
            contacts,
            next_cursor: None,
        })
    }

    async fn get_contact_for_team_for_viewer(
        &self,
        _team_id: &uuid::Uuid,
        contact_id: &uuid::Uuid,
        _include_hidden: bool,
        _actor: Option<&str>,
    ) -> Result<Option<CrmContact>, CrmError> {
        Ok(Some(CrmContact {
            linkedin_url: self
                .linkedin_writes
                .lock()
                .unwrap()
                .last()
                .cloned()
                .flatten(),
            role: self.role_writes.lock().unwrap().last().cloned().flatten(),
            ..bare_contact(*contact_id, None)
        }))
    }

    async fn get_contact_detail_for_team_for_viewer(
        &self,
        team_id: &uuid::Uuid,
        contact_id: &uuid::Uuid,
        include_hidden: bool,
        _actor: Option<&str>,
    ) -> Result<Option<crate::model::CrmContactDetail>, CrmError> {
        self.contact_detail_calls
            .lock()
            .unwrap()
            .push((*team_id, *contact_id, include_hidden));
        Ok(None)
    }

    async fn search_contacts_for_team_for_viewer(
        &self,
        _team_id: &uuid::Uuid,
        _query: &str,
        _limit: i64,
        _include_hidden: bool,
        _actor: Option<&str>,
    ) -> Result<Vec<CrmContact>, CrmError> {
        unimplemented!()
    }

    async fn list_contacts_sharing_addresses_for_viewer(
        &self,
        _team_id: &uuid::Uuid,
        _contact_id: &uuid::Uuid,
        _limit: i64,
        _actor: Option<&str>,
    ) -> Result<Vec<crate::model::SharedAddressContact>, CrmError> {
        unimplemented!()
    }

    async fn get_contact_by_email_for_team(
        &self,
        _team_id: &uuid::Uuid,
        _email: &str,
        _include_hidden: bool,
        _actor: Option<&str>,
    ) -> Result<Option<CrmContact>, CrmError> {
        unimplemented!()
    }

    async fn get_company_by_domain_for_team(
        &self,
        _team_id: &uuid::Uuid,
        _domain: &str,
        _include_hidden: bool,
        _actor: Option<&str>,
    ) -> Result<Option<CrmCompanyWithContacts>, CrmError> {
        unimplemented!()
    }

    async fn find_visible_company_ids_by_domains(
        &self,
        _team_id: &uuid::Uuid,
        _domains: &[String],
        _actor: Option<&str>,
    ) -> Result<std::collections::HashMap<String, uuid::Uuid>, CrmError> {
        unimplemented!()
    }

    async fn get_company_for_team_for_viewer(
        &self,
        _team_id: &uuid::Uuid,
        _company_id: &uuid::Uuid,
        _include_hidden: bool,
        _include_contacts: bool,
        _actor: Option<&str>,
    ) -> Result<Option<CrmCompanyWithContacts>, CrmError> {
        unimplemented!()
    }

    async fn get_team_settings(&self, _team_id: &uuid::Uuid) -> Result<CrmTeamSettings, CrmError> {
        Ok(CrmTeamSettings::default())
    }

    async fn update_team_settings(
        &self,
        _team_id: &uuid::Uuid,
        patch: &CrmTeamSettingsPatch,
    ) -> Result<CrmTeamSettings, CrmError> {
        // Echo the patch onto defaults so tests can see what got through.
        let mut settings = CrmTeamSettings::default();
        if let Some(role) = patch.edit_stages_role {
            settings.edit_stages_role = role;
        }
        if let Some(views) = &patch.team_views {
            settings.team_views = views.clone();
        }
        if let Some(default_id) = &patch.default_team_view_id {
            settings.default_team_view_id = default_id.clone();
        }
        if let Some(currency) = &patch.default_currency {
            settings.default_currency = currency.clone();
        }
        Ok(settings)
    }
}

fn service() -> CrmServiceImpl<StubRepo, NoOpCompanyMetadataResolver> {
    CrmServiceImpl::new(StubRepo::default(), NoOpCompanyMetadataResolver)
}

#[tokio::test]
async fn members_can_add_team_blocks_but_only_admins_can_remove_them() {
    let svc = service();
    let member = receipt_with_role(TeamRole::Member);
    let settings = svc
        .change_email_privacy(
            &member,
            &EmailPolicyActor::member(),
            EmailPrivacyChange::AddDomain {
                scope: EmailBlockScope::Team,
                domain: " Acme.example.com ".into(),
            },
        )
        .await
        .unwrap();
    assert!(!settings.can_remove_team_domains);
    let recorded = svc
        .companies_repository
        .privacy_changes
        .lock()
        .unwrap()
        .clone();
    assert_eq!(
        recorded,
        vec![(
            member.team_id(),
            "macro|user@example.com".into(),
            EmailPrivacyChange::AddDomain {
                scope: EmailBlockScope::Team,
                domain: "acme.example.com".into()
            }
        )]
    );
    let remove = EmailPrivacyChange::RemoveDomain {
        scope: EmailBlockScope::Team,
        domain: "acme.example.com".into(),
    };
    assert!(matches!(
        svc.change_email_privacy(&member, &EmailPolicyActor::member(), remove.clone())
            .await,
        Err(CrmError::SettingsAdminRequired)
    ));
    assert_eq!(
        svc.companies_repository
            .privacy_changes
            .lock()
            .unwrap()
            .len(),
        1
    );
    for role in [TeamRole::Admin, TeamRole::Owner] {
        assert!(
            svc.change_email_privacy(
                &receipt_with_role(role),
                &EmailPolicyActor::member(),
                remove.clone()
            )
            .await
            .unwrap()
            .can_remove_team_domains
        );
    }
}

#[tokio::test]
async fn only_admins_see_which_team_domains_come_from_archived_companies() {
    let svc = service();
    let settings = svc
        .email_privacy(&receipt_with_role(TeamRole::Member))
        .await
        .unwrap();
    assert!(settings.archived_team_domains.is_empty());
    for role in [TeamRole::Admin, TeamRole::Owner] {
        let settings = svc.email_privacy(&receipt_with_role(role)).await.unwrap();
        assert_eq!(
            settings.archived_team_domains,
            [("archived.example.com".to_owned(), uuid::Uuid::nil())].into()
        );
    }
}

#[tokio::test]
async fn personal_consent_and_exclusions_are_bound_to_the_authenticated_caller() {
    let svc = service();
    let member = receipt_with_role(TeamRole::Member);
    for change in [
        EmailPrivacyChange::SetConsent {
            enabled: true,
            link_id: Some(uuid::Uuid::nil()),
        },
        EmailPrivacyChange::SetConsent {
            enabled: false,
            link_id: None,
        },
        EmailPrivacyChange::RemoveDomain {
            scope: EmailBlockScope::Personal,
            domain: "acme.example.com".into(),
        },
    ] {
        svc.change_email_privacy(&member, &EmailPolicyActor::member(), change)
            .await
            .unwrap();
    }
    let calls = svc.companies_repository.privacy_changes.lock().unwrap();
    assert_eq!(calls.len(), 3);
    assert!(
        calls
            .iter()
            .all(|(team, user, _)| *team == member.team_id() && user == "macro|user@example.com")
    );
}

#[tokio::test]
async fn invalid_blocklist_domains_are_rejected_before_persistence() {
    let svc = service();
    let member = receipt_with_role(TeamRole::Member);
    for domain in [
        "",
        "*",
        "acme..com",
        "-acme.example.com",
        "acme-.com",
        "acme_com.test",
    ] {
        assert!(
            svc.change_email_privacy(
                &member,
                &EmailPolicyActor::member(),
                EmailPrivacyChange::AddDomain {
                    scope: EmailBlockScope::Personal,
                    domain: domain.into()
                }
            )
            .await
            .is_err(),
            "accepted {domain}"
        );
    }
    assert!(
        svc.companies_repository
            .privacy_changes
            .lock()
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn unconsented_ingestion_stops_before_metadata_or_contact_writes() {
    // All metadata/write methods on this stub panic; only admission returns false.
    service()
        .populate_contact(
            &uuid::Uuid::now_v7(),
            &uuid::Uuid::now_v7(),
            "owner@example.com",
            "person@acme.example.com",
            None,
            Utc::now(),
            Utc::now(),
            true,
        )
        .await
        .unwrap();
}

fn receipt_with_role(role: TeamRole) -> CrmTeamReceipt<MemberTeamRole> {
    let user = MacroUserIdStr::parse_from_str("macro|user@example.com")
        .unwrap()
        .into_owned();
    CrmTeamReceipt::from_team_receipt(
        EntityAccessReceipt::<MemberTeamRole>::try_new_authenticated_user(
            user,
            Entity {
                entity_id: uuid::Uuid::now_v7().to_string(),
                entity_type: EntityType::Team,
            },
            EntityPermission::TeamRole { role },
        )
        .unwrap(),
    )
    .unwrap()
}

fn contact_query(limit: u16) -> CrmContactListQuery {
    CrmContactListQuery {
        filter: filter_ast::Expr::Literal(
            item_filters::ast::crm_contact::CrmContactLiteral::Include,
        ),
        sort: CrmCompanyListSort::UpdatedAt,
        cursor: None,
        ascending: false,
        limit,
        listing: CrmContactListing::Page,
    }
}

fn bot_receipt(
    team_id: uuid::Uuid,
    scope: BotReceiptScope,
    role: TeamRole,
) -> CrmTeamReceipt<MemberTeamRole> {
    CrmTeamReceipt::from_team_receipt(
        EntityAccessReceipt::try_new_bot(
            BotId::new_from_uuid(uuid::Uuid::from_u128(123)).into_storage_id(),
            scope,
            Entity {
                entity_id: team_id.to_string(),
                entity_type: EntityType::Team,
            },
            EntityPermission::TeamRole { role },
        )
        .unwrap(),
    )
    .unwrap()
}

#[tokio::test]
async fn only_sync_reads_list_more_contacts_than_a_page() {
    let service = service();
    let viewer = "macro|user@example.com";
    for listing in [
        CrmContactListing::Page,
        CrmContactListing::SyncChunk,
        CrmContactListing::SyncMembership,
    ] {
        let mut query = contact_query(u16::MAX);
        query.listing = listing;
        service
            .list_contacts_for_soup(viewer, None, query)
            .await
            .unwrap();
    }
    let limits = service
        .companies_repository
        .contact_calls
        .lock()
        .unwrap()
        .iter()
        .map(|call| call.limit)
        .collect::<Vec<_>>();
    assert_eq!(
        limits,
        [
            MAX_CONTACT_SEARCH_LIMIT,
            MAX_CONTACT_SYNC_CHUNK,
            MAX_CONTACT_SYNC_CHUNK
        ]
    );
}

#[tokio::test]
async fn contact_listing_checks_viewer_and_bounds_page_size() {
    let service = service();
    let access = receipt_with_role(TeamRole::Member);
    let viewer = "macro|user@example.com";
    for (receipt, limit) in [(None, 0), (Some(&access), u16::MAX)] {
        service
            .list_contacts_for_soup(viewer, receipt, contact_query(limit))
            .await
            .unwrap();
    }
    assert_eq!(
        *service.companies_repository.contact_calls.lock().unwrap(),
        vec![
            ContactListCall {
                viewer_id: viewer.into(),
                team: None,
                limit: 1
            },
            ContactListCall {
                viewer_id: viewer.into(),
                team: None,
                limit: MAX_CONTACT_SEARCH_LIMIT
            },
        ]
    );
    let error = service
        .list_contacts_for_soup("macro|other@example.com", Some(&access), contact_query(10))
        .await
        .unwrap_err();
    assert!(matches!(error, CrmError::InvalidRequest(_)));
    assert_eq!(
        service
            .companies_repository
            .contact_calls
            .lock()
            .unwrap()
            .len(),
        2
    );
}

#[tokio::test]
async fn contact_listing_restricts_team_bots_and_preserves_hidden_permission() {
    let service = service();
    let team_id = uuid::Uuid::from_u128(42);
    for role in [TeamRole::Member, TeamRole::Admin] {
        let access = bot_receipt(team_id, BotReceiptScope::Team { team_id }, role);
        service
            .list_contacts_for_soup("bot-viewer", Some(&access), contact_query(20))
            .await
            .unwrap();
    }
    assert_eq!(
        *service.companies_repository.contact_calls.lock().unwrap(),
        vec![
            ContactListCall {
                viewer_id: "bot-viewer".into(),
                team: Some((team_id, false)),
                limit: 20
            },
            ContactListCall {
                viewer_id: "bot-viewer".into(),
                team: Some((team_id, true)),
                limit: 20
            },
        ]
    );
    for scope in [
        BotReceiptScope::Team {
            team_id: uuid::Uuid::from_u128(43),
        },
        BotReceiptScope::Channel {
            channel_id: uuid::Uuid::from_u128(44),
        },
    ] {
        let access = bot_receipt(team_id, scope, TeamRole::Admin);
        let error = service
            .list_contacts_for_soup("bot-viewer", Some(&access), contact_query(20))
            .await
            .unwrap_err();
        assert!(matches!(error, CrmError::InvalidRequest(_)));
    }
    assert_eq!(
        service
            .companies_repository
            .contact_calls
            .lock()
            .unwrap()
            .len(),
        2
    );
}

#[tokio::test]
async fn contact_listing_requires_a_user_bot_to_match_its_acting_user() {
    let service = service();
    let viewer = "macro|user@example.com";
    let access = bot_receipt(
        uuid::Uuid::from_u128(42),
        BotReceiptScope::User {
            acting_user: MacroUserIdStr::parse_from_str(viewer).unwrap().into_owned(),
        },
        TeamRole::Member,
    );
    service
        .list_contacts_for_soup(viewer, Some(&access), contact_query(20))
        .await
        .unwrap();
    assert_eq!(
        *service.companies_repository.contact_calls.lock().unwrap(),
        vec![ContactListCall {
            viewer_id: viewer.into(),
            team: None,
            limit: 20
        },]
    );
    let error = service
        .list_contacts_for_soup("macro|other@example.com", Some(&access), contact_query(20))
        .await
        .unwrap_err();
    assert!(matches!(error, CrmError::InvalidRequest(_)));
    assert_eq!(
        service
            .companies_repository
            .contact_calls
            .lock()
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn association_uses_the_viewer_scope_and_reports_invisible_records() {
    use crate::association::{CrmAssociation, CrmRecordAssociation};
    let company = uuid::Uuid::from_u128(7);
    let contact = uuid::Uuid::from_u128(8);
    let viewer = "macro|user@example.com";
    let resolved = CrmRecordAssociation::company(company, vec![contact]);
    let found = CrmServiceImpl::new(
        StubRepo {
            association: Some(resolved.clone()),
            ..StubRepo::default()
        },
        NoOpCompanyMetadataResolver,
    );
    assert_eq!(
        found
            .resolve_association(viewer, None, CrmAssociation::Company(company))
            .await
            .unwrap(),
        resolved
    );
    let team_id = uuid::Uuid::from_u128(42);
    let bot = bot_receipt(team_id, BotReceiptScope::Team { team_id }, TeamRole::Member);
    found
        .resolve_association("bot-viewer", Some(&bot), CrmAssociation::Company(company))
        .await
        .unwrap();
    assert_eq!(
        *found.companies_repository.association_calls.lock().unwrap(),
        vec![None, Some((team_id, false))]
    );
    let member = receipt_with_role(TeamRole::Member);
    assert!(matches!(
        found
            .resolve_association(
                "macro|other@example.com",
                Some(&member),
                CrmAssociation::Company(company)
            )
            .await,
        Err(CrmError::InvalidRequest(_))
    ));

    let missing = service();
    assert!(matches!(
        missing
            .resolve_association(viewer, None, CrmAssociation::Company(company))
            .await,
        Err(CrmError::CompanyNotFoundForTeam)
    ));
    assert!(matches!(
        missing
            .resolve_association(viewer, None, CrmAssociation::Contact(contact))
            .await,
        Err(CrmError::ContactNotFoundForTeam)
    ));
}

#[tokio::test]
async fn activity_edges_use_the_scope_resolve_association_uses() {
    use properties_types::EntityType;
    let found = service();
    let types = [EntityType::Task];
    found
        .activity_property_edges("macro|user@example.com", None, &types)
        .await
        .unwrap();
    let team_id = uuid::Uuid::from_u128(42);
    let bot = bot_receipt(team_id, BotReceiptScope::Team { team_id }, TeamRole::Member);
    found
        .activity_property_edges("bot-viewer", Some(&bot), &types)
        .await
        .unwrap();
    assert_eq!(
        *found.companies_repository.association_calls.lock().unwrap(),
        vec![None, Some((team_id, false))]
    );
    let member = receipt_with_role(TeamRole::Member);
    assert!(matches!(
        found
            .activity_property_edges("macro|other@example.com", Some(&member), &types)
            .await,
        Err(CrmError::InvalidRequest(_))
    ));
}

#[tokio::test]
async fn member_can_update_team_views_and_default() {
    let access = receipt_with_role(TeamRole::Member);
    let patch = CrmTeamSettingsPatch {
        team_views: Some(json!([{ "id": "v1" }])),
        default_team_view_id: Some(Some("v1".to_string())),
        ..Default::default()
    };
    let settings = service()
        .update_team_settings(&access, patch)
        .await
        .unwrap();
    assert_eq!(settings.team_views, json!([{ "id": "v1" }]));
    assert_eq!(settings.default_team_view_id, Some("v1".to_string()));
}

#[tokio::test]
async fn member_cannot_update_governance_fields() {
    let access = receipt_with_role(TeamRole::Member);
    for patch in [
        CrmTeamSettingsPatch {
            edit_stages_role: Some(CrmPermissionRole::Owner),
            ..Default::default()
        },
        CrmTeamSettingsPatch {
            move_closed_deals_role: Some(CrmPermissionRole::Owner),
            ..Default::default()
        },
        CrmTeamSettingsPatch {
            delete_records_role: Some(CrmPermissionRole::Owner),
            ..Default::default()
        },
        CrmTeamSettingsPatch {
            closed_stage_ids: Some(Some(vec![uuid::Uuid::now_v7()])),
            ..Default::default()
        },
        CrmTeamSettingsPatch {
            exclude_personal_emails: Some(false),
            ..Default::default()
        },
        CrmTeamSettingsPatch {
            default_currency: Some("CAD".into()),
            ..Default::default()
        },
    ] {
        let err = service()
            .update_team_settings(&access, patch)
            .await
            .unwrap_err();
        assert!(matches!(err, CrmError::SettingsAdminRequired));
    }
}

#[tokio::test]
async fn admin_and_owner_can_update_governance_fields() {
    for role in [TeamRole::Admin, TeamRole::Owner] {
        let access = receipt_with_role(role);
        let patch = CrmTeamSettingsPatch {
            edit_stages_role: Some(CrmPermissionRole::Owner),
            ..Default::default()
        };
        let settings = service()
            .update_team_settings(&access, patch)
            .await
            .unwrap();
        assert_eq!(settings.edit_stages_role, CrmPermissionRole::Owner);
    }
}

#[tokio::test]
async fn team_views_must_be_an_array() {
    let access = receipt_with_role(TeamRole::Admin);
    let patch = CrmTeamSettingsPatch {
        team_views: Some(json!({ "not": "an array" })),
        ..Default::default()
    };
    let err = service()
        .update_team_settings(&access, patch)
        .await
        .unwrap_err();
    assert!(matches!(err, CrmError::InvalidRequest(_)));
}

#[tokio::test]
async fn update_team_settings_validates_and_normalizes_default_currency() {
    let access = receipt_with_role(TeamRole::Admin);
    let saved = service()
        .update_team_settings(
            &access,
            CrmTeamSettingsPatch {
                default_currency: Some(" cad ".into()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(saved.default_currency, "CAD");

    for invalid in ["", "   ", "XYZ", "US"] {
        let err = service()
            .update_team_settings(
                &access,
                CrmTeamSettingsPatch {
                    default_currency: Some(invalid.into()),
                    ..Default::default()
                },
            )
            .await
            .unwrap_err();
        assert!(
            matches!(err, CrmError::InvalidRequest(_)),
            "currency {invalid:?}"
        );
    }
}

#[tokio::test]
async fn create_company_rejects_blank_name() {
    let access = receipt_with_role(TeamRole::Member);
    for name in ["", "   ", "\t\n"] {
        let err = service()
            .create_company(&access, name, Some("acme.example.com"))
            .await
            .unwrap_err();
        assert!(matches!(err, CrmError::InvalidRequest(_)), "name {name:?}");
    }
}

#[tokio::test]
async fn create_company_rejects_overlong_name() {
    let access = receipt_with_role(TeamRole::Member);
    let name = "x".repeat(201);
    let err = service()
        .create_company(&access, &name, Some("acme.example.com"))
        .await
        .unwrap_err();
    assert!(matches!(err, CrmError::InvalidRequest(_)));
}

#[tokio::test]
async fn create_company_rejects_malformed_domains() {
    let access = receipt_with_role(TeamRole::Member);
    for domain in [
        "acme",
        ".acme.example.com",
        "acme..com",
        "https://acme.example.com",
        "acme.example.com/about",
        "user@acme.example.com",
        "acme.example.com:8080",
        "acme .com",
    ] {
        let err = service()
            .create_company(&access, "Acme", Some(domain))
            .await
            .unwrap_err();
        assert!(
            matches!(err, CrmError::InvalidRequest(_)),
            "domain {domain:?}"
        );
    }
}

#[tokio::test]
async fn create_company_rejects_generic_email_domains() {
    let access = receipt_with_role(TeamRole::Member);
    for domain in [
        "gmail.com",
        "Yahoo.com",
        "outlook.com",
        "shard1050.mktomail.com",
        "bf01x.hubspotemail.net",
        "us-west-2.amazonses.com",
    ] {
        let err = service()
            .create_company(&access, "Acme", Some(domain))
            .await
            .unwrap_err();
        assert!(
            matches!(err, CrmError::InvalidRequest(_)),
            "domain {domain:?}"
        );
    }
}

fn company_receipt() -> CrmCompanyReceipt<ViewAccessLevel> {
    CrmCompanyReceipt::dangerously_internal(uuid::Uuid::now_v7(), uuid::Uuid::now_v7())
}

#[tokio::test]
async fn set_company_name_rejects_blank_name() {
    let access = company_receipt();
    for name in ["", "   ", "\t\n"] {
        let err = service().set_company_name(&access, name).await.unwrap_err();
        assert!(matches!(err, CrmError::InvalidRequest(_)), "name {name:?}");
    }
}

#[tokio::test]
async fn set_company_name_rejects_overlong_name() {
    let access = company_receipt();
    let name = "x".repeat(201);
    let err = service()
        .set_company_name(&access, &name)
        .await
        .unwrap_err();
    assert!(matches!(err, CrmError::InvalidRequest(_)));
}

fn contact_receipt() -> CrmContactReceipt<ViewAccessLevel> {
    CrmContactReceipt::dangerously_internal(uuid::Uuid::now_v7(), uuid::Uuid::now_v7())
}

#[tokio::test]
async fn set_contact_name_rejects_blank_name() {
    let access = contact_receipt();
    for name in ["", "   ", "\t\n"] {
        let err = service().set_contact_name(&access, name).await.unwrap_err();
        assert!(matches!(err, CrmError::InvalidRequest(_)), "name {name:?}");
    }
}

#[tokio::test]
async fn set_contact_name_rejects_overlong_name() {
    let access = contact_receipt();
    let name = "x".repeat(201);
    let err = service()
        .set_contact_name(&access, &name)
        .await
        .unwrap_err();
    assert!(matches!(err, CrmError::InvalidRequest(_)));
}

#[tokio::test]
async fn set_contact_linkedin_stores_the_profile_link_it_was_given() {
    let repo = StubRepo::default();
    let svc = CrmServiceImpl::new(repo.clone(), NoOpCompanyMetadataResolver);
    let access = contact_receipt();

    let contact = svc
        .set_contact_linkedin(&access, Some(" linkedin.com/in/ada-l/?trk=x "))
        .await
        .unwrap();
    assert_eq!(
        contact.linkedin_url.as_deref(),
        Some("https://www.linkedin.com/in/ada-l")
    );
    let cleared = svc.set_contact_linkedin(&access, None).await.unwrap();
    assert_eq!(cleared.linkedin_url, None);
    assert_eq!(
        *repo.linkedin_writes.lock().unwrap(),
        vec![Some("https://www.linkedin.com/in/ada-l".to_owned()), None]
    );
}

#[tokio::test]
async fn set_contact_linkedin_refuses_other_links_without_writing() {
    let repo = StubRepo::default();
    let svc = CrmServiceImpl::new(repo.clone(), NoOpCompanyMetadataResolver);
    let access = contact_receipt();
    for url in ["", "example.net/in/ada", "linkedin.com/company/acme"] {
        let err = svc
            .set_contact_linkedin(&access, Some(url))
            .await
            .unwrap_err();
        assert!(matches!(err, CrmError::InvalidRequest(_)), "url {url:?}");
    }
    assert!(repo.linkedin_writes.lock().unwrap().is_empty());
}

#[tokio::test]
async fn set_contact_role_stores_the_role_trimmed_and_clears_it() {
    let repo = StubRepo::default();
    let svc = CrmServiceImpl::new(repo.clone(), NoOpCompanyMetadataResolver);
    let access = contact_receipt();

    let contact = svc
        .set_contact_role(&access, Some("  Owner\n & CEO "))
        .await
        .unwrap();
    assert_eq!(contact.role.as_deref(), Some("Owner & CEO"));
    let cleared = svc.set_contact_role(&access, None).await.unwrap();
    assert_eq!(cleared.role, None);
    assert_eq!(
        *repo.role_writes.lock().unwrap(),
        vec![Some("Owner & CEO".to_owned()), None]
    );
}

#[tokio::test]
async fn set_contact_role_refuses_blank_or_overlong_text_without_writing() {
    let repo = StubRepo::default();
    let svc = CrmServiceImpl::new(repo.clone(), NoOpCompanyMetadataResolver);
    let access = contact_receipt();
    let overlong = "x".repeat(101);
    for role in ["", "  \t", overlong.as_str()] {
        let err = svc.set_contact_role(&access, Some(role)).await.unwrap_err();
        assert!(matches!(err, CrmError::InvalidRequest(_)), "role {role:?}");
    }
    assert!(repo.role_writes.lock().unwrap().is_empty());
}

#[derive(Debug, Default)]
struct RecordedChanges(Arc<Mutex<Vec<Told>>>);

fn record_viewer() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|member@example.com")
        .unwrap()
        .into_owned()
}

#[async_trait::async_trait]
impl crate::record_changes::RecordChanges for RecordedChanges {
    fn record_changed(&self, record: crate::record_changes::ChangedRecord) {
        self.0.lock().unwrap().push(Told::Changed(record));
    }

    async fn viewers(
        &self,
        records: &[crate::record_changes::ChangedRecord],
    ) -> Vec<crate::record_changes::RecordViewers> {
        self.0
            .lock()
            .unwrap()
            .push(Told::ReadViewers(records.to_vec()));
        records
            .iter()
            .map(|record| crate::record_changes::RecordViewers {
                record: *record,
                users: vec![record_viewer()],
            })
            .collect()
    }

    fn visibility_changed(
        &self,
        records: Vec<crate::record_changes::ChangedRecord>,
        viewers_before: Vec<crate::record_changes::RecordViewers>,
    ) {
        self.0
            .lock()
            .unwrap()
            .push(Told::VisibilityChanged(records, viewers_before));
    }

    fn company_visibility_changed(
        &self,
        company: uuid::Uuid,
        people: Vec<uuid::Uuid>,
        viewers_before: Vec<MacroUserIdStr<'static>>,
    ) {
        self.0.lock().unwrap().push(Told::CompanyVisibilityChanged(
            company,
            people,
            viewers_before,
        ));
    }
}

#[tokio::test]
async fn stored_field_edits_tell_the_record_viewers_and_refused_ones_do_not() {
    use crate::record_changes::ChangedRecord;
    let repo = StubRepo::default();
    let told = repo.told.clone();
    let svc = CrmServiceImpl::new(repo, NoOpCompanyMetadataResolver)
        .with_record_changes(Arc::new(RecordedChanges(told.clone())));
    let contact_id = uuid::Uuid::now_v7();
    let company_id = uuid::Uuid::now_v7();
    let team_id = uuid::Uuid::now_v7();
    let contact = CrmContactReceipt::<ViewAccessLevel>::dangerously_internal(contact_id, team_id);
    let company = CrmCompanyReceipt::<EditAccessLevel>::dangerously_internal(company_id, team_id);

    svc.set_contact_role(&contact, Some("Owner")).await.unwrap();
    svc.set_contact_role(&contact, Some("  "))
        .await
        .unwrap_err();
    svc.set_contact_linkedin(&contact, Some("linkedin.com/in/ada-l"))
        .await
        .unwrap();
    svc.set_contact_linkedin(&contact, Some("example.net/in/ada"))
        .await
        .unwrap_err();
    svc.set_email_sync(&company, false).await.unwrap();

    assert_eq!(
        *told.lock().unwrap(),
        vec![
            Told::Changed(ChangedRecord::Contact(contact_id)),
            Told::Changed(ChangedRecord::Contact(contact_id)),
            Told::Changed(ChangedRecord::Company(company_id)),
        ]
    );
}

#[tokio::test]
async fn a_create_storage_accepts_tells_the_new_records_viewers_and_a_refused_one_tells_no_one() {
    use crate::record_changes::ChangedRecord;
    use crate::record_visibility::RecordVisibility::Team;
    for creates_succeed in [false, true] {
        let repo = StubRepo {
            creates_succeed,
            ..StubRepo::default()
        };
        let told = repo.told.clone();
        let svc = CrmServiceImpl::new(repo, NoOpCompanyMetadataResolver)
            .with_record_changes(Arc::new(RecordedChanges(told.clone())));
        let member = receipt_with_role(TeamRole::Member);
        let person = person_company_receipt(uuid::Uuid::now_v7());

        let company = svc
            .create_company_with_request_id(&member, new_company(Team), None)
            .await;
        let contact = svc
            .create_contact_with_request_id(&person, NewContact::team("Jane", None), None)
            .await;

        let expected = match (company, contact) {
            (Ok(company), Ok(contact)) => vec![
                Told::Changed(ChangedRecord::Company(company.company.id)),
                Told::Changed(ChangedRecord::Contact(contact.id)),
            ],
            (Err(_), Err(_)) => Vec::new(),
            other => panic!("creates disagree: {other:?}"),
        };
        assert_eq!(expected.is_empty(), !creates_succeed);
        assert_eq!(*told.lock().unwrap(), expected);
    }
}

#[tokio::test]
async fn an_archive_reads_who_sees_the_company_before_it_writes_and_tells_them_of_it_and_its_people_after()
 {
    use crate::record_changes::{ChangedRecord, RecordViewers};
    let people = vec![uuid::Uuid::now_v7(), uuid::Uuid::now_v7()];
    let kims = uuid::Uuid::now_v7();
    let kim = "macro|kim@example.com";
    let repo = StubRepo {
        company_people: people.clone(),
        company_private_people: vec![(kims, kim.to_owned())],
        ..StubRepo::default()
    };
    let told = repo.told.clone();
    let svc = CrmServiceImpl::new(repo, NoOpCompanyMetadataResolver)
        .with_record_changes(Arc::new(RecordedChanges(told.clone())));
    let company = company_edit_receipt_with_role(TeamRole::Admin);
    let company_id = company.company_id().unwrap();

    svc.set_company_hidden(&company, true).await.unwrap();
    svc.set_company_hidden(&company, false).await.unwrap();

    // A private person is told to their owner alone, never to the company's
    // viewers, who never saw them.
    assert_eq!(
        *told.lock().unwrap(),
        vec![
            Told::ReadViewers(vec![ChangedRecord::Company(company_id)]),
            Told::WroteHidden(true),
            Told::CompanyVisibilityChanged(company_id, people.clone(), vec![record_viewer()]),
            Told::VisibilityChanged(
                vec![ChangedRecord::Contact(kims)],
                vec![RecordViewers {
                    record: ChangedRecord::Contact(kims),
                    users: vec![MacroUserIdStr::parse_from_str(kim).unwrap().into_owned()],
                }],
            ),
            Told::WroteHidden(false),
            Told::CompanyVisibilityChanged(company_id, people, Vec::new()),
            Told::VisibilityChanged(vec![ChangedRecord::Contact(kims)], Vec::new()),
        ]
    );
}

#[tokio::test]
async fn an_archive_or_restore_tells_every_person_it_sets_with_one_viewer_read() {
    use crate::record_changes::ChangedRecord;
    let new_people =
        |count: usize| -> Vec<uuid::Uuid> { (0..count).map(|_| uuid::Uuid::now_v7()).collect() };
    for hidden in [true, false] {
        let company_people = new_people(251);
        let archived_company_people = new_people(30);
        let repo = StubRepo {
            company_people: company_people.clone(),
            archived_company_people: archived_company_people.clone(),
            ..StubRepo::default()
        };
        let told = repo.told.clone();
        let svc = CrmServiceImpl::new(repo, NoOpCompanyMetadataResolver)
            .with_record_changes(Arc::new(RecordedChanges(told.clone())));
        let access = company_edit_receipt_with_role(TeamRole::Admin);
        let company = access.company_id().unwrap();

        svc.set_company_hidden(&access, hidden).await.unwrap();

        let told = told.lock().unwrap().clone();
        let company_read = Told::ReadViewers(vec![ChangedRecord::Company(company)]);
        assert_eq!(
            told.iter()
                .filter(|told| matches!(told, Told::ReadViewers(_)))
                .collect::<Vec<_>>(),
            hidden
                .then_some(&company_read)
                .into_iter()
                .collect::<Vec<_>>(),
            "hidden {hidden}"
        );
        let everyone = company_people
            .iter()
            .chain(&archived_company_people)
            .copied()
            .collect::<Vec<_>>();
        assert!(
            matches!(
                told.last(),
                Some(Told::CompanyVisibilityChanged(told_company, people, _))
                    if *told_company == company && *people == everyone
            ),
            "hidden {hidden}"
        );
    }
}

#[tokio::test]
async fn a_person_archive_tells_their_viewers_and_a_refused_or_failed_one_tells_no_one() {
    use crate::record_changes::{ChangedRecord, RecordViewers};
    let repo = StubRepo::default();
    let told = repo.told.clone();
    let hidden_write_fails = repo.hidden_write_fails.clone();
    let svc = CrmServiceImpl::new(repo, NoOpCompanyMetadataResolver)
        .with_record_changes(Arc::new(RecordedChanges(told.clone())));
    let person = contact_edit_receipt_with_role(TeamRole::Owner);
    let record = ChangedRecord::Contact(person.contact_id().unwrap());

    svc.set_contact_hidden(&person, true).await.unwrap();
    svc.set_contact_hidden(&contact_edit_receipt_with_role(TeamRole::Member), true)
        .await
        .unwrap_err();
    hidden_write_fails.store(true, std::sync::atomic::Ordering::SeqCst);
    svc.set_contact_hidden(&person, false).await.unwrap_err();
    svc.set_contact_hidden(&person, true).await.unwrap_err();

    assert_eq!(
        *told.lock().unwrap(),
        vec![
            Told::ReadViewers(vec![record]),
            Told::WroteHidden(true),
            Told::VisibilityChanged(
                vec![record],
                vec![RecordViewers {
                    record,
                    users: vec![record_viewer()],
                }],
            ),
            Told::ReadViewers(vec![record]),
        ]
    );
}

#[tokio::test]
async fn create_contact_rejects_blank_name() {
    let access = company_receipt();
    for name in ["", "   ", "\t\n"] {
        let err = service()
            .create_contact(&access, name, Some("jane@example.com"))
            .await
            .unwrap_err();
        assert!(matches!(err, CrmError::InvalidRequest(_)), "name {name:?}");
    }
}

#[tokio::test]
async fn create_contact_normalizes_optional_email() {
    let repo = StubRepo::default();
    let service = CrmServiceImpl::new(repo.clone(), NoOpCompanyMetadataResolver);
    let access = company_receipt();
    for email in [
        Some(" Jane@Example.com "),
        Some("jane@EXAMPLE.net"),
        Some("   "),
        None,
    ] {
        let _ = service.create_contact(&access, "Jane", email).await;
    }
    assert_eq!(
        *repo.created_contact_emails.lock().unwrap(),
        [
            r#"Some("jane@example.com")"#,
            r#"Some("jane@example.net")"#,
            "None",
            "None",
        ]
    );
}

#[tokio::test]
async fn create_contact_rejects_malformed_emails() {
    let access = company_receipt();
    for email in [
        "jane",
        "jane@",
        "@acme.example.com",
        "jane@acme",
        "ja ne@acme.example.com",
        "jane@ac me.com",
        "jane@@acme.example.com",
        "jane@acme.example.com/path",
    ] {
        let err = service()
            .create_contact(&access, "Jane", Some(email))
            .await
            .unwrap_err();
        assert!(
            matches!(err, CrmError::InvalidRequest(_)),
            "email {email:?}"
        );
    }
}

fn company_edit_receipt_with_role(role: TeamRole) -> CrmCompanyReceipt<EditAccessLevel> {
    CrmCompanyReceipt::dangerously_internal_with_role(
        uuid::Uuid::now_v7(),
        uuid::Uuid::now_v7(),
        role,
    )
}

fn contact_edit_receipt_with_role(role: TeamRole) -> CrmContactReceipt<EditAccessLevel> {
    CrmContactReceipt::dangerously_internal_with_role(
        uuid::Uuid::now_v7(),
        uuid::Uuid::now_v7(),
        role,
    )
}

#[tokio::test]
async fn set_email_sync_requires_admin_role() {
    let err = service()
        .set_email_sync(&company_edit_receipt_with_role(TeamRole::Member), true)
        .await
        .unwrap_err();
    assert!(matches!(err, CrmError::AdminRoleRequired));

    for role in [TeamRole::Admin, TeamRole::Owner] {
        service()
            .set_email_sync(&company_edit_receipt_with_role(role), true)
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn set_company_hidden_requires_admin_role() {
    for hidden in [true, false] {
        let err = service()
            .set_company_hidden(&company_edit_receipt_with_role(TeamRole::Member), hidden)
            .await
            .unwrap_err();
        assert!(matches!(err, CrmError::AdminRoleRequired));

        for role in [TeamRole::Admin, TeamRole::Owner] {
            service()
                .set_company_hidden(&company_edit_receipt_with_role(role), hidden)
                .await
                .unwrap();
        }
    }
}

#[tokio::test]
async fn malformed_emails_have_no_depopulate_target() {
    let team_id = uuid::Uuid::now_v7();
    for email in [
        "",
        "jane",
        "jane@",
        "@acme.test",
        "jane@@acme.test",
        "a@b@c.test",
    ] {
        let has_target = service()
            .has_depopulate_target(&team_id, email)
            .await
            .unwrap();
        assert!(!has_target, "email {email:?}");
    }
}

#[tokio::test]
async fn set_contact_hidden_requires_admin_role() {
    let err = service()
        .set_contact_hidden(&contact_edit_receipt_with_role(TeamRole::Member), true)
        .await
        .unwrap_err();
    assert!(matches!(err, CrmError::AdminRoleRequired));

    for role in [TeamRole::Admin, TeamRole::Owner] {
        service()
            .set_contact_hidden(&contact_edit_receipt_with_role(role), true)
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn blocking_a_domain_requires_admin_and_a_bare_domain() {
    let err = service()
        .set_domain_blocked(
            &receipt_with_role(TeamRole::Member),
            "acme.example.com",
            true,
        )
        .await
        .unwrap_err();
    assert!(matches!(err, CrmError::SettingsAdminRequired));

    let admin = receipt_with_role(TeamRole::Admin);
    for domain in ["", "https://example.com", "jane@example.com", "example"] {
        let err = service()
            .set_domain_blocked(&admin, domain, true)
            .await
            .unwrap_err();
        assert!(matches!(err, CrmError::InvalidRequest(_)), "{domain:?}");
    }
}

impl crate::auth::CrmMemberAccess for StubRepo {
    async fn member_has_crm_access(&self, _: uuid::Uuid, _: &str) -> Result<bool, CrmError> {
        Ok(!self
            .logo_access_denied
            .load(std::sync::atomic::Ordering::SeqCst))
    }
}

#[tokio::test]
async fn thread_exclusion_writes_are_disabled_without_an_injected_rollout_gate() {
    use crate::email_privacy::{EmailPrivacyChange, EmailPrivacyService};
    let service = service();
    let receipt = receipt_with_role(TeamRole::Owner);
    for excluded in [true, false] {
        assert!(matches!(
            service
                .change_email_privacy(
                    &receipt,
                    &EmailPolicyActor::member(),
                    EmailPrivacyChange::SetThreadExclusion {
                        thread_id: uuid::Uuid::now_v7(),
                        excluded,
                    }
                )
                .await,
            Err(CrmError::ThreadExclusionsUnavailable),
        ));
    }
}

#[tokio::test]
async fn contact_detail_reads_with_the_receipts_team_and_hidden_scope() {
    let service = service();
    let team_id = uuid::Uuid::from_u128(42);
    let contact_id = uuid::Uuid::from_u128(7);
    for role in [TeamRole::Member, TeamRole::Admin] {
        let user = MacroUserIdStr::parse_from_str("macro|user@example.com")
            .unwrap()
            .into_owned();
        let receipt = EntityAccessReceipt::<ViewAccessLevel>::try_new_authenticated_user(
            user,
            Entity {
                entity_id: contact_id.to_string(),
                entity_type: EntityType::CrmContact,
            },
            EntityPermission::AccessLevel {
                access_level: entity_access_core::models::AccessLevel::View,
            },
        )
        .unwrap();
        let access = CrmContactReceipt::new(receipt, team_id, role);
        assert!(
            service
                .get_contact_for_team(&access)
                .await
                .unwrap()
                .is_none()
        );
    }
    assert_eq!(
        *service
            .companies_repository
            .contact_detail_calls
            .lock()
            .unwrap(),
        vec![(team_id, contact_id, false), (team_id, contact_id, true)]
    );
}

#[derive(Debug, Default, Clone, Copy)]
struct NoOpCompanyMetadataResolver;

impl crate::company_metadata_resolver::CompanyMetadataResolver for NoOpCompanyMetadataResolver {
    async fn resolve(&self, _domain: &str) -> crate::company_metadata_resolver::DomainResolution {
        crate::company_metadata_resolver::DomainResolution::Unavailable
    }
}

#[tokio::test]
async fn company_search_matches_a_website_address_by_its_host() {
    let service = service();
    let team_id = uuid::Uuid::from_u128(42);
    let access = bot_receipt(team_id, BotReceiptScope::Team { team_id }, TeamRole::Member);
    let cases = [
        (
            Some("HTTPS://www.Acme.example/pricing?ref=ad#plans"),
            Some("Acme.example"),
        ),
        (Some("http://acme.example"), Some("acme.example")),
        (Some(" WWW.acme.example "), Some("acme.example")),
        (Some("acme.example/about"), Some("acme.example")),
        (Some("acme.example?ref=ad"), Some("acme.example")),
        (Some("Acme / Partners"), Some("Acme / Partners")),
        (Some("Who?"), Some("Who?")),
        (Some("  acme  "), Some("acme")),
        (Some("https://"), None),
        (Some("   "), None),
        (None, None),
    ];
    for (typed, _) in cases {
        service
            .list_companies_for_soup(
                &access,
                "bot-viewer",
                &[],
                CrmCompanyHiddenFilter::VisibleOnly,
                typed,
                CrmCompanyListSort::UpdatedAt,
                None,
                20,
            )
            .await
            .unwrap();
    }
    assert_eq!(
        *service
            .companies_repository
            .company_searches
            .lock()
            .unwrap(),
        cases
            .iter()
            .map(|(_, matched)| matched.map(str::to_owned))
            .collect::<Vec<_>>()
    );
}

#[derive(Debug)]
struct LogoImages {
    exists: bool,
    owner: &'static str,
    content_type: &'static str,
    valid_bytes: bool,
    revoke_on_copy: Option<Arc<std::sync::atomic::AtomicBool>>,
}

#[async_trait::async_trait]
impl crate::company_logo::CompanyLogoImages for LogoImages {
    async fn file(
        &self,
        _: uuid::Uuid,
    ) -> Result<Option<crate::company_logo::CompanyLogoFile>, CrmError> {
        if !self.exists {
            return Ok(None);
        }
        Ok(Some(crate::company_logo::CompanyLogoFile {
            owner_id: self.owner.to_owned(),
            content_type: self.content_type.to_owned(),
        }))
    }

    async fn copy_uploaded_image(
        &self,
        _: &str,
        _: uuid::Uuid,
        _: &str,
    ) -> Result<uuid::Uuid, CrmError> {
        if self.valid_bytes {
            Ok(uuid::Uuid::from_u128(33))
        } else {
            Err(CrmError::InvalidRequest("invalid logo image".into()))
        }
    }

    async fn copy_public_image(&self, _: &str, _: &str) -> Result<uuid::Uuid, CrmError> {
        if let Some(denied) = &self.revoke_on_copy {
            denied.store(true, std::sync::atomic::Ordering::SeqCst);
        }
        Ok(uuid::Uuid::from_u128(42))
    }
}

#[tokio::test]
async fn company_logo_requires_owned_valid_raster_image_and_can_reset() {
    use crate::company_logo::CompanyLogoUpdate;
    let access = CrmCompanyReceipt::<ViewAccessLevel>::new(
        EntityAccessReceipt::try_new_authenticated_user(
            MacroUserIdStr::parse_from_str("macro|user@example.com")
                .unwrap()
                .into_owned(),
            Entity {
                entity_id: uuid::Uuid::from_u128(1).to_string(),
                entity_type: EntityType::CrmCompany,
            },
            EntityPermission::AccessLevel {
                access_level: entity_access_core::models::AccessLevel::Edit,
            },
        )
        .unwrap(),
        uuid::Uuid::from_u128(2),
        TeamRole::Member,
    );
    let repo = StubRepo::default();
    for (exists, owner, content_type, valid_bytes) in [
        (false, "macro|user@example.com", "image/png", true),
        (true, "macro|other@example.com", "image/png", true),
        (true, "macro|user@example.com", "image/svg+xml", true),
        (true, "macro|user@example.com", "image/png", false),
    ] {
        let svc = CrmServiceImpl::new(repo.clone(), NoOpCompanyMetadataResolver)
            .with_company_logo_images(Arc::new(LogoImages {
                exists,
                owner,
                content_type,
                valid_bytes,
                revoke_on_copy: None,
            }));
        assert!(matches!(
            svc.set_company_logo(&access, CompanyLogoUpdate::File(uuid::Uuid::from_u128(3)))
                .await,
            Err(CrmError::InvalidRequest(_))
        ));
    }
    assert!(repo.logo_writes.lock().unwrap().is_empty());
    let svc = CrmServiceImpl::new(repo.clone(), NoOpCompanyMetadataResolver)
        .with_company_logo_images(Arc::new(LogoImages {
            exists: true,
            owner: "macro|user@example.com",
            content_type: "image/png",
            valid_bytes: true,
            revoke_on_copy: None,
        }));
    svc.set_company_logo(&access, CompanyLogoUpdate::File(uuid::Uuid::from_u128(3)))
        .await
        .unwrap();
    svc.set_company_logo(
        &access,
        CompanyLogoUpdate::PublicUrl("https://example.com/logo.png".into()),
    )
    .await
    .unwrap();
    svc.set_company_logo(&access, CompanyLogoUpdate::Automatic)
        .await
        .unwrap();
    assert_eq!(
        *repo.logo_writes.lock().unwrap(),
        [
            Some(uuid::Uuid::from_u128(33)),
            Some(uuid::Uuid::from_u128(42)),
            None
        ]
    );

    repo.logo_access_denied
        .store(true, std::sync::atomic::Ordering::SeqCst);
    assert!(matches!(
        svc.set_company_logo(&access, CompanyLogoUpdate::Automatic)
            .await,
        Err(CrmError::AccessDenied)
    ));
    assert_eq!(repo.logo_writes.lock().unwrap().len(), 3);
}

#[tokio::test]
async fn company_logo_rechecks_access_after_public_image_import() {
    let access = CrmCompanyReceipt::<ViewAccessLevel>::new(
        EntityAccessReceipt::try_new_authenticated_user(
            MacroUserIdStr::parse_from_str("macro|user@example.com")
                .unwrap()
                .into_owned(),
            Entity {
                entity_id: uuid::Uuid::from_u128(1).to_string(),
                entity_type: EntityType::CrmCompany,
            },
            EntityPermission::AccessLevel {
                access_level: entity_access_core::models::AccessLevel::Edit,
            },
        )
        .unwrap(),
        uuid::Uuid::from_u128(2),
        TeamRole::Member,
    );
    let repo = StubRepo::default();
    let svc = CrmServiceImpl::new(repo.clone(), NoOpCompanyMetadataResolver)
        .with_company_logo_images(Arc::new(LogoImages {
            exists: true,
            owner: "macro|user@example.com",
            content_type: "image/png",
            valid_bytes: true,
            revoke_on_copy: Some(repo.logo_access_denied.clone()),
        }));
    assert!(matches!(
        svc.set_company_logo(
            &access,
            crate::company_logo::CompanyLogoUpdate::PublicUrl(
                "https://example.com/logo.png".into()
            )
        )
        .await,
        Err(CrmError::AccessDenied)
    ));
    assert!(repo.logo_writes.lock().unwrap().is_empty());
}

/// A scoped run (one that sends nothing, or an artifact page) never has the
/// server fetch a URL it names, which would carry data to a host it chooses
/// in the URL itself. Its uploads and the automatic logo still save.
#[tokio::test]
async fn a_scoped_run_imports_no_logo_from_a_url() {
    use crate::company_logo::CompanyLogoUpdate;
    use agent_attribution::{
        context::{Attribution, scope_attribution},
        scope::SessionScope,
    };
    let access = CrmCompanyReceipt::<ViewAccessLevel>::new(
        EntityAccessReceipt::try_new_authenticated_user(
            MacroUserIdStr::parse_from_str("macro|user@example.com")
                .unwrap()
                .into_owned(),
            Entity {
                entity_id: uuid::Uuid::from_u128(1).to_string(),
                entity_type: EntityType::CrmCompany,
            },
            EntityPermission::AccessLevel {
                access_level: entity_access_core::models::AccessLevel::Edit,
            },
        )
        .unwrap(),
        uuid::Uuid::from_u128(2),
        TeamRole::Member,
    );
    for scope in [SessionScope::NoSend, SessionScope::ArtifactUse] {
        let repo = StubRepo::default();
        let fetched = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let svc = CrmServiceImpl::new(repo.clone(), NoOpCompanyMetadataResolver)
            .with_company_logo_images(Arc::new(LogoImages {
                exists: true,
                owner: "macro|user@example.com",
                content_type: "image/png",
                valid_bytes: true,
                revoke_on_copy: Some(fetched.clone()),
            }));
        let scoped = Attribution {
            scope: Some(scope),
            program: true,
            ..Attribution::default()
        };
        scope_attribution(scoped, async {
            assert!(
                matches!(
                    svc.set_company_logo(
                        &access,
                        CompanyLogoUpdate::PublicUrl("https://example.test/?d=secret".into()),
                    )
                    .await,
                    Err(CrmError::LogoUrlImportRefused)
                ),
                "{scope:?}"
            );
            assert!(
                !fetched.load(std::sync::atomic::Ordering::SeqCst),
                "{scope:?} fetched the URL"
            );
            assert!(repo.logo_writes.lock().unwrap().is_empty(), "{scope:?}");

            svc.set_company_logo(&access, CompanyLogoUpdate::File(uuid::Uuid::from_u128(3)))
                .await
                .unwrap();
            svc.set_company_logo(&access, CompanyLogoUpdate::Automatic)
                .await
                .unwrap();
        })
        .await;
        assert_eq!(
            *repo.logo_writes.lock().unwrap(),
            [Some(uuid::Uuid::from_u128(33)), None],
            "{scope:?}"
        );
    }
}

#[tokio::test]
async fn soup_company_hidden_policy_matches_single_company_role_rules() {
    let svc = service();
    let company_id = uuid::Uuid::from_u128(99);
    let member = receipt_with_role(TeamRole::Member);
    let admin = receipt_with_role(TeamRole::Admin);
    let owner = receipt_with_role(TeamRole::Owner);

    // Explicit archived listing still rejects plain members with AdminRoleRequired.
    let err = svc
        .list_companies_for_soup(
            &member,
            "macro|user@example.com",
            &[company_id],
            CrmCompanyHiddenFilter::HiddenOnly,
            None,
            CrmCompanyListSort::UpdatedAt,
            None,
            20,
        )
        .await
        .unwrap_err();
    assert!(matches!(err, CrmError::AdminRoleRequired));

    // Exact-ID IncludeHidden admits archived rows for admins/owners on bounded
    // batches (`<= MAX_EXACT_ID_INCLUDE_HIDDEN`), narrows to VisibleOnly for
    // plain members (no error), and never widens empty-id or oversized lists.
    let oversized_ids = vec![company_id; crate::companies_repo::MAX_EXACT_ID_INCLUDE_HIDDEN + 1];
    for (access, ids, requested) in [
        (
            &admin,
            &[company_id][..],
            CrmCompanyHiddenFilter::IncludeHidden,
        ),
        (
            &owner,
            &[company_id][..],
            CrmCompanyHiddenFilter::IncludeHidden,
        ),
        (
            &member,
            &[company_id][..],
            CrmCompanyHiddenFilter::IncludeHidden,
        ),
        (&admin, &[][..], CrmCompanyHiddenFilter::IncludeHidden),
        (&owner, &[][..], CrmCompanyHiddenFilter::IncludeHidden),
        (
            &admin,
            oversized_ids.as_slice(),
            CrmCompanyHiddenFilter::IncludeHidden,
        ),
        (&admin, &[][..], CrmCompanyHiddenFilter::HiddenOnly),
    ] {
        svc.list_companies_for_soup(
            access,
            "macro|user@example.com",
            ids,
            requested,
            None,
            CrmCompanyListSort::UpdatedAt,
            None,
            20,
        )
        .await
        .unwrap();
    }
    assert_eq!(
        *svc.companies_repository
            .company_hidden_filters
            .lock()
            .unwrap(),
        vec![
            CrmCompanyHiddenFilter::IncludeHidden,
            CrmCompanyHiddenFilter::IncludeHidden,
            CrmCompanyHiddenFilter::VisibleOnly,
            CrmCompanyHiddenFilter::VisibleOnly,
            CrmCompanyHiddenFilter::VisibleOnly,
            CrmCompanyHiddenFilter::VisibleOnly,
            CrmCompanyHiddenFilter::HiddenOnly,
        ]
    );
}

impl crate::contact_phones::ContactPhonesRepository for StubRepo {
    async fn contact_phones_for_viewer(
        &self,
        _team_id: &uuid::Uuid,
        _contact_id: &uuid::Uuid,
        _include_hidden: bool,
        _actor: Option<&str>,
    ) -> Result<Option<Vec<crate::contact_phones::ContactPhone>>, CrmError> {
        unimplemented!("StubRepo.contact_phones_for_viewer")
    }

    async fn set_contact_phones_for_viewer(
        &self,
        _team_id: &uuid::Uuid,
        _contact_id: &uuid::Uuid,
        _phones: &[phone_number::PhoneNumber],
        _include_hidden: bool,
        _actor: Option<&str>,
    ) -> Result<Option<Vec<crate::contact_phones::ContactPhone>>, CrmError> {
        unimplemented!("StubRepo.set_contact_phones")
    }

    async fn add_contact_phones_for_viewer(
        &self,
        _team_id: &uuid::Uuid,
        _phones: &[(uuid::Uuid, phone_number::PhoneNumber)],
        _source: crate::contact_phones::PhoneSource,
        _include_hidden: bool,
        _actor: Option<&str>,
    ) -> Result<u64, CrmError> {
        unimplemented!("StubRepo.add_contact_phones")
    }
}

#[tokio::test]
async fn phone_writes_stay_off_until_rollout_and_stop_again_when_disabled() {
    let rollout = crate::contact_phones::ContactPhonesRollout::default();
    let svc = service().with_phone_rollout(std::sync::Arc::new(rollout.clone()));
    let cloned = svc.clone();
    let team_id = uuid::Uuid::now_v7();
    let contact = CrmContactReceipt::dangerously_internal(uuid::Uuid::now_v7(), team_id);
    let team = CrmTeamReceipt::dangerously_internal(team_id);
    let without_adapter = service();
    for service in [&svc, &cloned, &without_adapter] {
        assert!(matches!(
            service.set_contact_phones(&contact, &[]).await,
            Err(CrmError::ContactPhonesUnavailable)
        ));
        assert!(matches!(
            service.append_contact_phones(&contact, &[]).await,
            Err(CrmError::ContactPhonesUnavailable)
        ));
        assert!(matches!(
            service.import_contact_phones(&team, &[]).await,
            Err(CrmError::ContactPhonesUnavailable)
        ));
    }
    rollout.set(true);
    // An enabled write reaches validation after the existing contact read.
    assert!(matches!(
        cloned
            .set_contact_phones(&contact, &["invalid".into()])
            .await,
        Err(CrmError::InvalidRequest(_))
    ));
    // Both writes refuse a number outside its country's ranges that the
    // contact doesn't already have.
    assert!(matches!(
        cloned
            .set_contact_phones(&contact, &["+1 211 555 0143".into()])
            .await,
        Err(CrmError::InvalidRequest(message)) if message.contains("not a valid number")
    ));
    assert!(matches!(
        cloned
            .append_contact_phones(&contact, &["+1 211 555 0143".into()])
            .await,
        Err(CrmError::InvalidRequest(message)) if message.contains("not a valid number")
    ));
    rollout.set(false);
    assert!(matches!(
        cloned
            .set_contact_phones(&contact, &["invalid".into()])
            .await,
        Err(CrmError::ContactPhonesUnavailable)
    ));
}

#[tokio::test]
async fn phone_writes_ask_for_a_retry_when_the_rollout_cannot_be_read() {
    #[derive(Debug)]
    struct Unreadable;

    #[async_trait::async_trait]
    impl crate::contact_phones::ContactPhonesGate for Unreadable {
        async fn enabled(&self) -> Result<bool, CrmError> {
            Err(CrmError::ContactPhonesAvailabilityUnknown)
        }
    }

    let svc = service().with_phone_rollout(std::sync::Arc::new(Unreadable));
    let team_id = uuid::Uuid::now_v7();
    let contact = CrmContactReceipt::dangerously_internal(uuid::Uuid::now_v7(), team_id);
    let team = CrmTeamReceipt::dangerously_internal(team_id);
    assert!(matches!(
        svc.set_contact_phones(&contact, &["+1 415 555 0143".into()])
            .await,
        Err(CrmError::ContactPhonesAvailabilityUnknown)
    ));
    assert!(matches!(
        svc.append_contact_phones(&contact, &["+1 415 555 0143".into()])
            .await,
        Err(CrmError::ContactPhonesAvailabilityUnknown)
    ));
    assert!(matches!(
        svc.import_contact_phones(&team, &[]).await,
        Err(CrmError::ContactPhonesAvailabilityUnknown)
    ));
    assert!(matches!(
        svc.phone_numbers_enabled().await,
        Err(CrmError::ContactPhonesAvailabilityUnknown)
    ));
}

#[tokio::test]
async fn noop_service_returns_typed_refusal_for_atomic_domain_contact_create() {
    let team = CrmTeamReceipt::dangerously_internal(uuid::Uuid::now_v7());
    assert!(matches!(
        NoOpCrmService
            .create_contact_with_domain_company(&team, "Person", "person@acme.example.com")
            .await,
        Err(CrmError::InvalidRequest(_))
    ));
}

#[tokio::test]
async fn automated_senders_do_not_populate_crm() {
    let repo = StubRepo {
        admit_contribution: true,
        ..StubRepo::default()
    };
    let svc = CrmServiceImpl::new(repo.clone(), NoOpCompanyMetadataResolver);
    let team_id = uuid::Uuid::now_v7();
    let link_id = uuid::Uuid::now_v7();
    let now = Utc::now();

    for automated in [
        "noreply@acme.example.com",
        "No-Reply@acme.example.com",
        "team.no_reply.bot@acme.example.com",
        "donotreply@acme.example.com",
        "do-not-reply@acme.example.com",
        "notifications@acme.example.com",
        "Notifications+weekly@acme.example.com",
        "mailer-daemon@acme.example.com",
        "postmaster@acme.example.com",
        "bounce-team@acme.example.com",
        "review_requested@noreply.acme.example.com",
        "person@No-Reply.Acme.example.com",
        "person@donotreply.mail.acme.example.com",
        "person@eu.notifications.acme.example.com",
        "person@bounce.mail.acme.example.com",
    ] {
        svc.populate_contact(
            &team_id,
            &link_id,
            "owner@example.com",
            automated,
            Some("Automated"),
            now,
            now,
            true,
        )
        .await
        .unwrap();
        svc.populate_contact_without_hints(
            &team_id,
            &link_id,
            "owner@example.com",
            automated,
            Some("Automated"),
        )
        .await
        .unwrap();
    }
    assert!(
        repo.populated_emails.lock().unwrap().is_empty(),
        "automated addresses populated: {:?}",
        repo.populated_emails.lock().unwrap()
    );

    for allowed in [
        "person@acme.example.com",
        "support@acme.example.com",
        "person@mail.acme.example.com",
        "person@bouncer.acme.example.com",
    ] {
        svc.populate_contact(
            &team_id,
            &link_id,
            "owner@example.com",
            allowed,
            Some("Person"),
            now,
            now,
            true,
        )
        .await
        .unwrap();
    }
    assert_eq!(
        *repo.populated_emails.lock().unwrap(),
        vec![
            "person@acme.example.com",
            "support@acme.example.com",
            "person@mail.acme.example.com",
            "person@bouncer.acme.example.com",
        ]
    );
}

#[derive(Debug)]
struct PrivateRecordsOn;

#[async_trait::async_trait]
impl crate::record_visibility::PrivateRecordsGate for PrivateRecordsOn {
    async fn enabled_for(&self, _: MacroUserIdStr<'_>) -> Result<bool, CrmError> {
        Ok(true)
    }
}

/// A rollout that couldn't be read.
#[derive(Debug)]
struct PrivateRecordsUnknown;

#[async_trait::async_trait]
impl crate::record_visibility::PrivateRecordsGate for PrivateRecordsUnknown {
    async fn enabled_for(&self, _: MacroUserIdStr<'_>) -> Result<bool, CrmError> {
        Err(CrmError::PrivateRecordsAvailabilityUnknown)
    }
}

impl crate::record_visibility::RecordVisibilityRepository for StubRepo {
    async fn company_visibility(
        &self,
        _team: uuid::Uuid,
        _company: uuid::Uuid,
        _actor: &str,
    ) -> Result<Option<crate::record_visibility::RecordVisibilityFacts>, CrmError> {
        Ok(Some(owned_facts(false)))
    }

    async fn contact_visibility(
        &self,
        _team: uuid::Uuid,
        _contact: uuid::Uuid,
        _actor: &str,
    ) -> Result<Option<crate::record_visibility::RecordVisibilityFacts>, CrmError> {
        Ok(Some(owned_facts(false)))
    }

    async fn set_company_visibility(
        &self,
        _team: uuid::Uuid,
        _company: uuid::Uuid,
        _actor: &str,
        to: crate::record_visibility::RecordVisibility,
    ) -> Result<Option<crate::record_visibility::VisibilitySet>, CrmError> {
        Ok(Some(crate::record_visibility::VisibilitySet {
            facts: owned_facts(to == crate::record_visibility::RecordVisibility::Private),
            changed: true,
        }))
    }

    async fn set_contact_visibility(
        &self,
        _team: uuid::Uuid,
        _contact: uuid::Uuid,
        _actor: &str,
        to: crate::record_visibility::RecordVisibility,
    ) -> Result<Option<crate::record_visibility::VisibilitySet>, CrmError> {
        Ok(Some(crate::record_visibility::VisibilitySet {
            facts: owned_facts(to == crate::record_visibility::RecordVisibility::Private),
            changed: true,
        }))
    }

    async fn company_people_page(
        &self,
        _team: uuid::Uuid,
        _company: uuid::Uuid,
        after: Option<uuid::Uuid>,
        limit: i64,
    ) -> Result<Vec<uuid::Uuid>, CrmError> {
        let people: Vec<uuid::Uuid> = self
            .company_people
            .iter()
            .chain(&self.archived_company_people)
            .copied()
            .collect();
        let start = after.map_or(0, |after| {
            people
                .iter()
                .position(|id| *id == after)
                .map_or(people.len(), |at| at + 1)
        });
        Ok(people
            .into_iter()
            .skip(start)
            .take(usize::try_from(limit).unwrap())
            .collect())
    }
}

/// Facts of a record its caller added and owns.
fn owned_facts(private: bool) -> crate::record_visibility::RecordVisibilityFacts {
    crate::record_visibility::RecordVisibilityFacts {
        private,
        is_owner: true,
        is_creator: true,
        own_mail: false,
        other_mail: false,
        inherited_private: false,
        other_private_child: false,
    }
}

fn session(user: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(user).unwrap().into_owned()
}

#[tokio::test]
async fn a_company_made_private_or_shared_again_tells_all_its_people_with_the_companys_viewers() {
    use crate::record_changes::ChangedRecord;
    use crate::record_visibility::{RecordVisibility, RecordVisibilityApi};
    use entity_access_core::models::EditAccessLevel;
    let people: Vec<uuid::Uuid> = (0..450).map(|_| uuid::Uuid::now_v7()).collect();
    let archived: Vec<uuid::Uuid> = (0..3).map(|_| uuid::Uuid::now_v7()).collect();
    let repo = StubRepo {
        company_people: people.clone(),
        archived_company_people: archived.clone(),
        ..StubRepo::default()
    };
    let told = repo.told.clone();
    let svc = CrmServiceImpl::new(repo, NoOpCompanyMetadataResolver)
        .with_private_records_gate(Arc::new(PrivateRecordsOn))
        .with_record_changes(Arc::new(RecordedChanges(told.clone())));
    let company_id = uuid::Uuid::from_u128(9);
    let access = CrmCompanyReceipt::new(
        EntityAccessReceipt::<EditAccessLevel>::dangerously_assert_authenticated_user(
            session("macro|owner@example.com"),
            &company_id.to_string(),
            EntityType::CrmCompany,
        ),
        uuid::Uuid::from_u128(42),
        TeamRole::Member,
    );

    svc.set_company_visibility(&access, RecordVisibility::Private)
        .await
        .unwrap();
    svc.set_company_visibility(&access, RecordVisibility::Team)
        .await
        .unwrap();

    let everyone: Vec<uuid::Uuid> = people.iter().chain(&archived).copied().collect();
    assert_eq!(
        *told.lock().unwrap(),
        vec![
            Told::ReadViewers(vec![ChangedRecord::Company(company_id)]),
            Told::CompanyVisibilityChanged(company_id, everyone.clone(), vec![record_viewer()]),
            Told::CompanyVisibilityChanged(company_id, everyone, vec![]),
        ]
    );
}

#[tokio::test]
async fn moving_a_person_tells_whoever_saw_them_before_once_it_commits() {
    use crate::record_changes::{ChangedRecord, RecordViewers};
    use entity_access_core::models::EditAccessLevel;
    let contact_id = uuid::Uuid::from_u128(7);
    let access = CrmContactReceipt::new(
        EntityAccessReceipt::<EditAccessLevel>::dangerously_assert_authenticated_user(
            session("macro|user@example.com"),
            &contact_id.to_string(),
            EntityType::CrmContact,
        ),
        uuid::Uuid::from_u128(42),
        TeamRole::Member,
    );
    let record = ChangedRecord::Contact(contact_id);
    for (gated, succeeds, expected) in [
        (
            true,
            true,
            vec![
                Told::ReadViewers(vec![record]),
                Told::VisibilityChanged(
                    vec![record],
                    vec![RecordViewers {
                        record,
                        users: vec![record_viewer()],
                    }],
                ),
            ],
        ),
        (
            false,
            true,
            vec![Told::VisibilityChanged(vec![record], vec![])],
        ),
        (true, false, vec![Told::ReadViewers(vec![record])]),
    ] {
        let repo = StubRepo {
            contact_updates_succeed: succeeds,
            ..StubRepo::default()
        };
        let told = repo.told.clone();
        let mut svc = CrmServiceImpl::new(repo, NoOpCompanyMetadataResolver)
            .with_record_changes(Arc::new(RecordedChanges(told.clone())));
        if gated {
            svc = svc.with_private_records_gate(Arc::new(PrivateRecordsOn));
        }
        let _ = svc
            .set_contact_company(&access, uuid::Uuid::from_u128(9))
            .await;
        assert_eq!(
            *told.lock().unwrap(),
            expected,
            "gated {gated}, succeeds {succeeds}"
        );
    }
}

#[tokio::test]
async fn only_a_persons_own_session_may_move_a_team_person_into_or_out_of_a_private_company() {
    use entity_access_core::models::EditAccessLevel;
    let team_id = uuid::Uuid::from_u128(42);
    let contact_id = uuid::Uuid::from_u128(7);
    let user = MacroUserIdStr::parse_from_str("macro|user@example.com")
        .unwrap()
        .into_owned();
    let person = EntityAccessReceipt::<EditAccessLevel>::dangerously_assert_authenticated_user(
        user.clone(),
        &contact_id.to_string(),
        EntityType::CrmContact,
    );
    let agent = EntityAccessReceipt::<EditAccessLevel>::dangerously_assert_bot(
        BotId::new_from_uuid(uuid::Uuid::from_u128(123)).into_storage_id(),
        BotReceiptScope::User { acting_user: user },
        &contact_id.to_string(),
        EntityType::CrmContact,
    );
    let gated = service().with_private_records_gate(Arc::new(PrivateRecordsOn));
    for receipt in [person.clone(), agent] {
        let access = CrmContactReceipt::new(receipt, team_id, TeamRole::Member);
        let _ = gated
            .set_contact_company(&access, uuid::Uuid::from_u128(9))
            .await;
        let _ = gated.unlink_contact_company(&access).await;
    }
    assert_eq!(
        *gated
            .companies_repository
            .contact_updates_may_change_visibility
            .lock()
            .unwrap(),
        [true, true, false, false]
    );
    let ungated = service();
    let access = CrmContactReceipt::new(person, team_id, TeamRole::Member);
    let _ = ungated
        .set_contact_company(&access, uuid::Uuid::from_u128(9))
        .await;
    let _ = ungated.unlink_contact_company(&access).await;
    assert_eq!(
        *ungated
            .companies_repository
            .contact_updates_may_change_visibility
            .lock()
            .unwrap(),
        [false, false]
    );
}

#[tokio::test]
async fn a_move_that_changes_visibility_asks_for_a_retry_when_the_rollout_cant_be_read() {
    use entity_access_core::models::EditAccessLevel;
    let team_id = uuid::Uuid::from_u128(42);
    let contact_id = uuid::Uuid::from_u128(7);
    let user = MacroUserIdStr::parse_from_str("macro|user@example.com")
        .unwrap()
        .into_owned();
    let access = CrmContactReceipt::new(
        EntityAccessReceipt::<EditAccessLevel>::dangerously_assert_authenticated_user(
            user,
            &contact_id.to_string(),
            EntityType::CrmContact,
        ),
        team_id,
        TeamRole::Member,
    );
    for (unknown, changes_visibility, expected) in [
        (
            true,
            true,
            Some(CrmError::PrivateRecordsAvailabilityUnknown),
        ),
        (true, false, None),
        (false, true, Some(CrmError::PrivateRecordsUnavailable)),
    ] {
        let repo = StubRepo {
            contact_updates_succeed: true,
            contact_updates_change_visibility: changes_visibility,
            ..StubRepo::default()
        };
        let mut svc = CrmServiceImpl::new(repo, NoOpCompanyMetadataResolver);
        if unknown {
            svc = svc.with_private_records_gate(Arc::new(PrivateRecordsUnknown));
        }
        let moved = svc
            .set_contact_company(&access, uuid::Uuid::from_u128(9))
            .await;
        let unlinked = svc.unlink_contact_company(&access).await;
        for result in [moved, unlinked] {
            assert_eq!(
                result.err().map(|error| error.to_string()),
                expected.as_ref().map(ToString::to_string),
                "unknown {unknown}, changes visibility {changes_visibility}"
            );
        }
        assert_eq!(
            *svc.companies_repository
                .contact_updates_may_change_visibility
                .lock()
                .unwrap(),
            [false, false]
        );
    }
}

fn new_company(visibility: crate::record_visibility::RecordVisibility) -> NewCompany<'static> {
    NewCompany {
        name: "Acme",
        domain: None,
        visibility,
    }
}

fn person_company_receipt(team_id: uuid::Uuid) -> CrmCompanyReceipt<ViewAccessLevel> {
    let company_id = uuid::Uuid::now_v7();
    CrmCompanyReceipt::new(
        EntityAccessReceipt::<ViewAccessLevel>::dangerously_assert_authenticated_user(
            session("macro|user@example.com"),
            &company_id.to_string(),
            EntityType::CrmCompany,
        ),
        team_id,
        TeamRole::Member,
    )
}

#[tokio::test]
async fn only_a_persons_own_session_with_private_records_on_creates_a_record_kept_to_them() {
    use crate::record_visibility::RecordVisibility::{Private, Team};
    let team_id = uuid::Uuid::now_v7();
    let person = person_company_receipt(team_id);
    let agent = CrmCompanyReceipt::new(
        EntityAccessReceipt::<ViewAccessLevel>::dangerously_assert_bot(
            BotId::new_from_uuid(uuid::Uuid::from_u128(123)).into_storage_id(),
            BotReceiptScope::User {
                acting_user: session("macro|user@example.com"),
            },
            &uuid::Uuid::now_v7().to_string(),
            EntityType::CrmCompany,
        ),
        team_id,
        TeamRole::Member,
    );
    let off = service();
    let unknown = service().with_private_records_gate(Arc::new(PrivateRecordsUnknown));
    let on = service().with_private_records_gate(Arc::new(PrivateRecordsOn));
    for (svc, access, expected) in [
        (&off, &person, CrmError::PrivateRecordsUnavailable),
        (
            &unknown,
            &person,
            CrmError::PrivateRecordsAvailabilityUnknown,
        ),
        (&on, &agent, CrmError::AccessDenied),
    ] {
        let refused = svc
            .create_contact_with_request_id(
                access,
                NewContact {
                    visibility: Private,
                    ..NewContact::team("Jane", None)
                },
                None,
            )
            .await
            .unwrap_err();
        assert_eq!(refused.to_string(), expected.to_string());
        assert!(svc.companies_repository.creates.lock().unwrap().is_empty());
    }
    let by_program = agent_attribution::context::as_program(on.create_contact_with_request_id(
        &person,
        NewContact {
            visibility: Private,
            ..NewContact::team("Jane", None)
        },
        None,
    ))
    .await;
    assert!(
        matches!(by_program, Err(CrmError::PrivateRecordsUnavailable)),
        "{by_program:?}"
    );
    assert!(on.companies_repository.creates.lock().unwrap().is_empty());

    let _ = on
        .create_contact_with_request_id(
            &person,
            NewContact {
                visibility: Private,
                ..NewContact::team("Jane", None)
            },
            None,
        )
        .await;
    let _ = off
        .create_contact_with_request_id(&person, NewContact::team("Jane", None), None)
        .await;
    assert_eq!(
        *on.companies_repository.creates.lock().unwrap(),
        [StoredCreate {
            private: true,
            ..StoredCreate::team()
        }]
    );
    assert_eq!(
        *off.companies_repository.creates.lock().unwrap(),
        [StoredCreate::team()]
    );

    let member = receipt_with_role(TeamRole::Member);
    let refused = off
        .create_company_with_request_id(&member, new_company(Private), None)
        .await
        .unwrap_err();
    assert!(matches!(refused, CrmError::PrivateRecordsUnavailable));
    let _ = on
        .create_company_with_request_id(&member, new_company(Private), None)
        .await;
    let _ = off
        .create_company_with_request_id(&member, new_company(Team), None)
        .await;
    assert_eq!(
        on.companies_repository.creates.lock().unwrap().last(),
        Some(&StoredCreate {
            private: true,
            ..StoredCreate::team()
        })
    );
    assert_eq!(
        off.companies_repository.creates.lock().unwrap().as_slice(),
        [StoredCreate::team(), StoredCreate::team()]
    );
}

#[tokio::test]
async fn a_new_persons_role_linkedin_and_numbers_are_checked_as_their_own_edits_are() {
    let access = person_company_receipt(uuid::Uuid::now_v7());
    let rollout = crate::contact_phones::ContactPhonesRollout::default();
    let svc = service().with_phone_rollout(Arc::new(rollout.clone()));
    let phones = ["+1 202 555 0143".to_owned(), "+12025550143".to_owned()];
    let detailed = NewContact {
        role: Some("  Head   of\nSales "),
        linkedin_url: Some("linkedin.com/in/jane-roe/"),
        phones: &phones,
        ..NewContact::team("Jane", None)
    };

    let refused = svc
        .create_contact_with_request_id(&access, detailed, None)
        .await
        .unwrap_err();
    assert!(matches!(refused, CrmError::ContactPhonesUnavailable));
    rollout.set(true);
    let _ = svc
        .create_contact_with_request_id(&access, detailed, None)
        .await;
    let _ = svc
        .create_contact_with_request_id(
            &access,
            NewContact {
                role: Some("   "),
                linkedin_url: Some(""),
                ..NewContact::team("Jane", None)
            },
            None,
        )
        .await;
    assert_eq!(
        *svc.companies_repository.creates.lock().unwrap(),
        [
            StoredCreate {
                role: Some("Head of Sales".into()),
                linkedin_url: Some("https://www.linkedin.com/in/jane-roe".into()),
                phones: vec!["+12025550143".into()],
                ..StoredCreate::team()
            },
            StoredCreate::team(),
        ]
    );

    let long_role = "x".repeat(101);
    let invalid_phones = ["+1 202 555".to_owned()];
    for invalid in [
        NewContact {
            role: Some(&long_role),
            ..NewContact::team("Jane", None)
        },
        NewContact {
            linkedin_url: Some("example.com/in/jane"),
            ..NewContact::team("Jane", None)
        },
        NewContact {
            phones: &invalid_phones,
            ..NewContact::team("Jane", None)
        },
    ] {
        let refused = svc
            .create_contact_with_request_id(&access, invalid, None)
            .await
            .unwrap_err();
        assert!(matches!(refused, CrmError::InvalidRequest(_)), "{refused}");
    }
    assert_eq!(svc.companies_repository.creates.lock().unwrap().len(), 2);
}
