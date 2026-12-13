//! In-memory test doubles for CRM company GraphQL archive tests.

use super::*;

#[derive(Clone, Default)]
pub(super) struct RoleTeamAccessService;

impl RoleTeamAccessService {
    pub(super) fn new() -> Self {
        Self
    }

    fn role_and_id(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Option<(&'static str, TeamRole)> {
        match user_id.as_ref() {
            OWNER_USER => Some((OWNER_USER, TeamRole::Owner)),
            ADMIN_USER => Some((ADMIN_USER, TeamRole::Admin)),
            MEMBER_USER => Some((MEMBER_USER, TeamRole::Member)),
            _ => None,
        }
    }
}

impl EntityAccessService for RoleTeamAccessService {
    async fn generate_entity_access_receipt<T: RequiredPermission>(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
        _user_org_id: Option<i64>,
        entity_id: &str,
        entity_type: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        let Some((static_id, role)) = self.role_and_id(user_id) else {
            return Err(AccessError::Unauthorized);
        };
        if entity_type != EntityType::Team {
            return Err(AccessError::Unauthorized);
        }
        EntityAccessReceipt::try_new_authenticated_user(
            MacroUserIdStr::parse_from_str(static_id).unwrap(),
            entity_access_core::models::Entity {
                entity_id: entity_id.to_owned(),
                entity_type,
            },
            EntityPermission::TeamRole { role },
        )
    }

    async fn generate_bot_entity_access_receipt<T: RequiredPermission>(
        &self,
        _: BotId,
        _: BotAccessScope,
        _: &str,
        _: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        Err(AccessError::Unauthorized)
    }

    async fn get_access_level(
        &self,
        _: Option<&MacroUserId<Lowercase<'_>>>,
        _: &str,
        _: EntityType,
    ) -> Result<Option<AccessLevel>, AccessError> {
        Ok(None)
    }

    async fn check_access(
        &self,
        _: Option<&MacroUserId<Lowercase<'_>>>,
        _: &str,
        _: EntityType,
        _: AccessLevel,
    ) -> Result<AccessLevel, AccessError> {
        Err(AccessError::Unauthorized)
    }

    async fn check_public_access(
        &self,
        _: &str,
        _: EntityType,
        _: AccessLevel,
    ) -> Result<AccessLevel, AccessError> {
        Err(AccessError::Unauthorized)
    }

    async fn get_entity_permission(
        &self,
        _: Option<&MacroUserId<Lowercase<'_>>>,
        _: &str,
        _: EntityType,
        _: Option<i64>,
    ) -> Result<EntityPermission, AccessError> {
        Err(AccessError::Unauthorized)
    }

    async fn get_crm_entity_permission_with_team(
        &self,
        _: Option<&MacroUserId<Lowercase<'_>>>,
        _: &str,
        _: EntityType,
    ) -> Result<(EntityPermission, Uuid, TeamRole), AccessError> {
        Err(AccessError::Unauthorized)
    }

    async fn get_users_by_entity(
        &self,
        _: &str,
        _: EntityType,
    ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
        Ok(Vec::new())
    }

    async fn get_call_channel(&self, _: &Uuid) -> Result<Option<CallChannelInfo>, AccessError> {
        Ok(None)
    }

    async fn get_call_channel_by_channel_id(
        &self,
        _: &Uuid,
    ) -> Result<Option<CallChannelInfo>, AccessError> {
        Ok(None)
    }

    async fn get_user_team(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Result<Option<UserTeamInfo>, AccessError> {
        Ok(self.role_and_id(user_id).map(|(_, role)| UserTeamInfo {
            team_id: TEAM_ID,
            role,
        }))
    }
}

#[derive(Clone)]
pub(super) struct RoleTestState {
    pub(super) authorization: MacroAuthorizationState<FakeAuthorizationService>,
    pub(super) email: EmailRouterState<CountingEmailService>,
    pub(super) entity_access: Arc<RoleTeamAccessService>,
}

impl axum::extract::FromRef<RoleTestState> for MacroAuthorizationState<FakeAuthorizationService> {
    fn from_ref(state: &RoleTestState) -> Self {
        state.authorization.clone()
    }
}

impl axum::extract::FromRef<RoleTestState> for EmailRouterState<CountingEmailService> {
    fn from_ref(state: &RoleTestState) -> Self {
        state.email.clone()
    }
}

impl axum::extract::FromRef<RoleTestState> for Arc<RoleTeamAccessService> {
    fn from_ref(state: &RoleTestState) -> Self {
        Arc::clone(&state.entity_access)
    }
}

#[derive(Clone, Default)]
pub(super) struct RecordingPropertiesReader {
    pub(super) asked: Arc<Mutex<Vec<entity_kind::Entity<'static>>>>,
}

impl graphql_properties::EntityPropertyReader for RecordingPropertiesReader {
    async fn get_definitions(
        &self,
        _: &MacroUserIdStr<'static>,
        _: graphql_properties::GraphqlPropertyDefinitionScope,
        _: Option<properties_types::EntityType>,
    ) -> Result<Vec<PropertyDefinition>, rootcause::Report> {
        Ok(Vec::new())
    }

    async fn get_definitions_with_options(
        &self,
        _: &MacroUserIdStr<'static>,
        _: graphql_properties::GraphqlPropertyDefinitionScope,
        _: Option<properties_types::EntityType>,
    ) -> Result<Vec<PropertyDefinitionWithOptions>, rootcause::Report> {
        Ok(Vec::new())
    }

    async fn get_options(
        &self,
        _: &MacroUserIdStr<'static>,
        _: &[Uuid],
    ) -> Result<HashMap<Uuid, Vec<PropertyOption>>, rootcause::Report> {
        Ok(HashMap::new())
    }

    async fn get_tag_sets(
        &self,
        _: &MacroUserIdStr<'static>,
    ) -> Result<Vec<properties_core::model::TagSet>, rootcause::Report> {
        Ok(Vec::new())
    }

    async fn get_properties(
        &self,
        _: &MacroUserIdStr<'static>,
        keys: &[entity_kind::Entity<'static>],
    ) -> Result<
        HashMap<entity_kind::Entity<'static>, Vec<EntityPropertyWithDefinition>>,
        rootcause::Report,
    > {
        self.asked.lock().unwrap().extend(keys.iter().cloned());
        Ok(HashMap::new())
    }
}

#[derive(Clone, Copy)]
pub(super) struct NoOpMetadataResolver;

impl CompanyMetadataResolver for NoOpMetadataResolver {
    async fn resolve(&self, _: &str) -> DomainResolution {
        DomainResolution::Unavailable
    }
}

#[derive(Clone)]
pub(super) struct InMemoryCompaniesRepo {
    pub(super) companies: Vec<CrmCompanyForSoup>,
    pub(super) private_owners: HashMap<Uuid, String>,
    /// When each viewer last opened a company, as their own history records.
    pub(super) viewed: Vec<(&'static str, Uuid, DateTime<Utc>)>,
}

impl CrmMemberAccess for InMemoryCompaniesRepo {
    async fn member_has_crm_access(&self, team_id: Uuid, _: &str) -> Result<bool, CrmError> {
        Ok(team_id == TEAM_ID)
    }
}

impl EmailPrivacyRepository for InMemoryCompaniesRepo {
    async fn email_consent(
        &self,
        _: Uuid,
        _: &str,
        _: Option<Uuid>,
    ) -> Result<EmailContributionConsent, CrmError> {
        unimplemented!()
    }
    async fn excluded_email_threads(
        &self,
        _: Uuid,
        _: &str,
        _: Option<Uuid>,
        _: Option<Uuid>,
    ) -> Result<crm_core::email_privacy::ExcludedEmailThreads, CrmError> {
        unimplemented!()
    }
    async fn contribution_mailbox(
        &self,
        _: Uuid,
        _: &str,
    ) -> Result<Option<EmailContributionMailbox>, CrmError> {
        unimplemented!()
    }
    async fn may_contribute_contact(&self, _: Uuid, _: Uuid, _: &str) -> Result<bool, CrmError> {
        unimplemented!()
    }
    async fn email_privacy(&self, _: Uuid, _: &str) -> Result<EmailPrivacySettings, CrmError> {
        unimplemented!()
    }
    async fn change_email_privacy(
        &self,
        _: Uuid,
        _: &str,
        _: &crm_core::email_policy_api::EmailPolicyActor,
        _: EmailPrivacyChange,
    ) -> Result<(), CrmError> {
        unimplemented!()
    }
}

impl crm_core::contact_phones::ContactPhonesRepository for InMemoryCompaniesRepo {
    async fn contact_phones_for_viewer(
        &self,
        _: &Uuid,
        _: &Uuid,
        _: bool,
        _: Option<&str>,
    ) -> Result<Option<Vec<crm_core::contact_phones::ContactPhone>>, CrmError> {
        unimplemented!()
    }
    async fn set_contact_phones_for_viewer(
        &self,
        _: &Uuid,
        _: &Uuid,
        _: &[crm_core::contact_phones::PhoneNumber],
        _: bool,
        _: Option<&str>,
    ) -> Result<Option<Vec<crm_core::contact_phones::ContactPhone>>, CrmError> {
        unimplemented!()
    }
    async fn add_contact_phones_for_viewer(
        &self,
        _: &Uuid,
        _: &[(Uuid, crm_core::contact_phones::PhoneNumber)],
        _: crm_core::contact_phones::PhoneSource,
        _: bool,
        _: Option<&str>,
    ) -> Result<u64, CrmError> {
        unimplemented!()
    }
}

impl CompaniesRepository for InMemoryCompaniesRepo {
    async fn live_contact_interactions(
        &self,
        _: Uuid,
        _: Uuid,
        _: &str,
    ) -> Result<Option<crm_core::email_policy_work::EmailPolicyInteraction>, CrmError> {
        unimplemented!()
    }
    async fn current_member_authority(
        &self,
        _: &str,
    ) -> Result<Option<crm_core::companies_repo::CrmMemberAuthority>, CrmError> {
        Ok(Some(crm_core::companies_repo::CrmMemberAuthority::new(
            TEAM_ID, true, 0,
        )))
    }
    async fn list_contacts_for_soup(
        &self,
        _: CrmContactListScope<'_>,
        _: &str,
        _: &CrmContactListQuery,
    ) -> Result<Vec<CrmContactForSoup>, CrmError> {
        Ok(Vec::new())
    }
    async fn resolve_activity(
        &self,
        _: CrmContactListScope<'_>,
    ) -> Result<crm_core::association::CrmRecordAssociation, CrmError> {
        unimplemented!()
    }
    async fn preview_companies(
        &self,
        _: &str,
        _: &[Uuid],
    ) -> Result<Vec<crm_core::previews::CrmCompanyPreview>, CrmError> {
        unimplemented!()
    }
    async fn preview_contacts(
        &self,
        _: &str,
        _: &[Uuid],
    ) -> Result<Vec<crm_core::previews::CrmContactPreview>, CrmError> {
        unimplemented!()
    }
    async fn activity_property_edges(
        &self,
        _: CrmContactListScope<'_>,
        _: &[properties_types::EntityType],
    ) -> Result<Vec<crm_core::association::CrmActivityEdge>, CrmError> {
        unimplemented!()
    }
    async fn resolve_association(
        &self,
        _: CrmContactListScope<'_>,
        _: crm_core::association::CrmAssociation,
    ) -> Result<Option<crm_core::association::CrmRecordAssociation>, CrmError> {
        unimplemented!()
    }
    async fn populate_contact(
        &self,
        _: &Uuid,
        _: &Uuid,
        _: &str,
        _: &str,
        _: Option<&str>,
        _: DateTime<Utc>,
        _: DateTime<Utc>,
        _: bool,
    ) -> Result<(), CrmError> {
        unimplemented!()
    }
    async fn create_company_for_team_with_id(
        &self,
        _: &Uuid,
        _: Option<&str>,
        _: &str,
        _: DateTime<Utc>,
        _: crm_core::companies_repo::ManualCreateOptions<'_>,
    ) -> Result<CrmCompanyWithContacts, CrmError> {
        unimplemented!()
    }
    async fn create_contact_for_company_with_id(
        &self,
        _: crm_core::companies_repo::ContactCompanyTarget,
        _: Option<&str>,
        _: &str,
        _: DateTime<Utc>,
        _: crm_core::companies_repo::ManualCreateOptions<'_>,
    ) -> Result<CrmContact, CrmError> {
        unimplemented!()
    }
    async fn create_contact_with_domain_company(
        &self,
        _: &Uuid,
        _: crm_core::companies_repo::NewDomainContact<'_>,
    ) -> Result<(CrmContact, bool), CrmError> {
        unimplemented!()
    }
    async fn reserve_import_request(
        &self,
        _: &crm_core::import_requests::ImportRequest,
        _: crm_core::import_requests::ImportRecordKind,
    ) -> Result<crm_core::import_requests::ImportReceipt, CrmError> {
        unimplemented!()
    }
    async fn read_import_request(
        &self,
        _: &crm_core::import_requests::ImportRequest,
        _: crm_core::import_requests::ImportRecordKind,
    ) -> Result<Option<crm_core::import_requests::ImportReceipt>, CrmError> {
        unimplemented!()
    }
    async fn complete_import_request(
        &self,
        _: &crm_core::import_requests::ImportRequest,
        _: Option<&str>,
    ) -> Result<(), CrmError> {
        unimplemented!()
    }
    async fn import_record_now_for_viewer(
        &self,
        _: &Uuid,
        _: crm_core::import_requests::ImportRecordKind,
        _: &Uuid,
        _: Option<&str>,
    ) -> Result<Option<Uuid>, CrmError> {
        unimplemented!()
    }
    async fn populate_unfiled_contact(
        &self,
        _: &Uuid,
        _: &Uuid,
        _: &str,
        _: &str,
        _: Option<&str>,
    ) -> Result<(), CrmError> {
        unimplemented!()
    }
    async fn create_contact_for_team_with_id(
        &self,
        _: &Uuid,
        _: Option<&str>,
        _: &str,
        _: DateTime<Utc>,
        _: crm_core::companies_repo::ManualCreateOptions<'_>,
    ) -> Result<CrmContact, CrmError> {
        unimplemented!()
    }
    async fn create_contact_for_email_domain_with_id(
        &self,
        _: &Uuid,
        _: &str,
        _: &str,
        _: DateTime<Utc>,
        _: crm_core::companies_repo::ManualCreateOptions<'_>,
    ) -> Result<CrmContact, CrmError> {
        unimplemented!()
    }
    async fn list_blocked_domains_for_viewer(
        &self,
        _: &Uuid,
        _: Option<&str>,
    ) -> Result<Vec<crm_core::model::CrmBlockedDomain>, CrmError> {
        unimplemented!()
    }
    async fn block_domain(&self, _: &Uuid, _: &str) -> Result<(), CrmError> {
        unimplemented!()
    }
    async fn unblock_domain_for_viewer(
        &self,
        _: &Uuid,
        _: &str,
        _: Option<&str>,
    ) -> Result<(), CrmError> {
        unimplemented!()
    }
    async fn lookup_domain_metadata(&self, _: &str) -> Result<Option<DomainMetadata>, CrmError> {
        unimplemented!()
    }
    async fn upsert_domain_metadata(&self, _: &str, _: &DomainMetadata) -> Result<(), CrmError> {
        unimplemented!()
    }
    async fn insert_pending_domain(&self, _: &str) -> Result<(), CrmError> {
        unimplemented!()
    }
    async fn claim_pending_domains(
        &self,
        _: i64,
        _: i16,
        _: DateTime<Utc>,
    ) -> Result<Vec<String>, CrmError> {
        unimplemented!()
    }
    async fn depopulate_contact(
        &self,
        _: &Uuid,
        _: &Uuid,
        _: &str,
        _: &str,
    ) -> Result<DepopulateContactOutcome, CrmError> {
        unimplemented!()
    }
    async fn has_depopulate_target(&self, _: &Uuid, _: &str, _: &str) -> Result<bool, CrmError> {
        unimplemented!()
    }
    async fn link_contact_pairs_with_sources(
        &self,
        _: &[(Uuid, String)],
    ) -> Result<Vec<(Uuid, String)>, CrmError> {
        unimplemented!()
    }
    async fn depopulate_link_in_team(&self, _: &Uuid, _: &Uuid) -> Result<(), CrmError> {
        unimplemented!()
    }
    async fn get_team_id_for_user(&self, _: &str) -> Result<Option<Uuid>, CrmError> {
        unimplemented!()
    }
    async fn set_email_sync_for_viewer(
        &self,
        _: &Uuid,
        _: &Uuid,
        _: bool,
        _: Option<&str>,
    ) -> Result<(), CrmError> {
        unimplemented!()
    }
    async fn set_company_hidden_for_viewer(
        &self,
        _: &Uuid,
        _: &Uuid,
        _: bool,
        _: Option<&str>,
    ) -> Result<crm_core::companies_repo::CompanyHiddenPeople, CrmError> {
        unimplemented!()
    }
    async fn set_company_custom_logo(
        &self,
        _: &Uuid,
        _: &Uuid,
        _: Option<Uuid>,
        _: &str,
        _: bool,
    ) -> Result<(), CrmError> {
        unimplemented!()
    }
    async fn set_company_custom_name_for_viewer(
        &self,
        _: &Uuid,
        _: &Uuid,
        _: &str,
        _: bool,
        _: Option<&str>,
    ) -> Result<(), CrmError> {
        unimplemented!()
    }
    async fn set_contact_name_for_viewer(
        &self,
        _: &Uuid,
        _: &Uuid,
        _: &str,
        _: bool,
        _: Option<&str>,
    ) -> Result<(), CrmError> {
        unimplemented!()
    }
    async fn set_contact_linkedin_for_viewer(
        &self,
        _: &Uuid,
        _: &Uuid,
        _: Option<&str>,
        _: bool,
        _: Option<&str>,
    ) -> Result<(), CrmError> {
        unimplemented!()
    }

    async fn set_contact_role_for_viewer(
        &self,
        _: &Uuid,
        _: &Uuid,
        _: Option<&str>,
        _: bool,
        _: Option<&str>,
    ) -> Result<(), CrmError> {
        unimplemented!()
    }
    async fn update_contact_for_viewer(
        &self,
        _: &Uuid,
        _: &Uuid,
        _: &crm_core::contact_update::ContactFieldUpdate,
        _: bool,
        _: Option<&str>,
        _: bool,
    ) -> Result<CrmContact, CrmError> {
        unimplemented!()
    }
    async fn update_company_domains(
        &self,
        _: &Uuid,
        _: &Uuid,
        _: &crm_core::company_domains::CompanyDomainUpdate,
        _: crm_core::company_domains::CompanyDomainEditor,
        _: Option<&str>,
    ) -> Result<CrmCompanyWithContacts, CrmError> {
        unimplemented!()
    }
    async fn set_contact_hidden_for_viewer(
        &self,
        _: &Uuid,
        _: &Uuid,
        _: bool,
        _: Option<&str>,
    ) -> Result<(), CrmError> {
        unimplemented!()
    }
    async fn crm_scope_precheck_for_viewer(
        &self,
        _: &Uuid,
        _: &[String],
        _: &[String],
        _: Option<&str>,
    ) -> Result<CrmScopePrecheck, CrmError> {
        unimplemented!()
    }
    async fn list_companies_for_soup_for_viewer(
        &self,
        team_id: &Uuid,
        user_id: &str,
        actor: Option<&str>,
        company_ids: &[Uuid],
        hidden: CrmCompanyHiddenFilter,
        _search: Option<&str>,
        sort: CrmCompanyListSort,
        cursor: Option<CrmCompanySoupCursor>,
        limit: i64,
    ) -> Result<Vec<CrmCompanyForSoup>, CrmError> {
        let mut rows: Vec<CrmCompanyForSoup> = self
            .companies
            .iter()
            .filter(|c| c.company.team_id == *team_id)
            .filter(|c| {
                self.private_owners
                    .get(&c.company.id)
                    .is_none_or(|owner| Some(owner.as_str()) == actor)
            })
            .filter(|c| company_ids.is_empty() || company_ids.contains(&c.company.id))
            .filter(|c| match hidden {
                CrmCompanyHiddenFilter::VisibleOnly => !c.company.hidden,
                CrmCompanyHiddenFilter::HiddenOnly => c.company.hidden,
                CrmCompanyHiddenFilter::IncludeHidden => {
                    if (1..=crm_core::companies_repo::MAX_EXACT_ID_INCLUDE_HIDDEN)
                        .contains(&company_ids.len())
                    {
                        true
                    } else {
                        !c.company.hidden
                    }
                }
            })
            .cloned()
            .map(|mut row| {
                row.viewed_at = self
                    .viewed
                    .iter()
                    .find(|(viewer, id, _)| *viewer == user_id && *id == row.company.id)
                    .map(|(_, _, at)| *at);
                row
            })
            .collect();

        match sort {
            CrmCompanyListSort::UpdatedAt
            | CrmCompanyListSort::CreatedAt
            | CrmCompanyListSort::ViewedAt
            | CrmCompanyListSort::ViewedUpdated => {
                rows.sort_by(|a, b| {
                    b.company
                        .updated_at
                        .cmp(&a.company.updated_at)
                        .then_with(|| b.company.id.to_string().cmp(&a.company.id.to_string()))
                });
                if let Some(cursor) = cursor {
                    let cursor_key = (cursor.last_sort_ts, cursor.last_id.to_string());
                    rows.retain(|c| (c.company.updated_at, c.company.id.to_string()) < cursor_key);
                }
            }
            CrmCompanyListSort::Name { ascending } => {
                let sort_key = |c: &CrmCompanyForSoup| {
                    c.name
                        .as_deref()
                        .or_else(|| c.company.domains.first().map(|d| d.domain.as_str()))
                        .map(|s| s.trim().to_ascii_lowercase())
                };
                rows.sort_by(|a, b| {
                    let ka = sort_key(a);
                    let kb = sort_key(b);
                    let ord = match (&ka, &kb) {
                        (Some(x), Some(y)) => {
                            if ascending {
                                x.cmp(y)
                            } else {
                                y.cmp(x)
                            }
                        }
                        (Some(_), None) => std::cmp::Ordering::Less,
                        (None, Some(_)) => std::cmp::Ordering::Greater,
                        (None, None) => std::cmp::Ordering::Equal,
                    };
                    ord.then_with(|| b.company.updated_at.cmp(&a.company.updated_at))
                        .then_with(|| b.company.id.to_string().cmp(&a.company.id.to_string()))
                });
                if let Some(cursor) = cursor {
                    let cursor_name = cursor.last_name.map(|s| s.trim().to_ascii_lowercase());
                    let cursor_tie = (cursor.last_sort_ts, cursor.last_id.to_string());
                    rows.retain(|c| {
                        let name = sort_key(c);
                        let tie = (c.company.updated_at, c.company.id.to_string());
                        match (&cursor_name, &name) {
                            (None, None) => tie < cursor_tie,
                            (None, Some(_)) => false,
                            (Some(_), None) => true,
                            (Some(cn), Some(n)) => {
                                (if ascending { n > cn } else { n < cn })
                                    || (n == cn && tie < cursor_tie)
                            }
                        }
                    });
                }
            }
        }
        rows.truncate(usize::try_from(limit.max(0)).unwrap_or(0));
        Ok(rows)
    }
    async fn list_contacts_for_company_for_viewer(
        &self,
        _: &Uuid,
        _: &Uuid,
        _: bool,
        _: Option<&str>,
    ) -> Result<Vec<CrmContact>, CrmError> {
        unimplemented!()
    }
    async fn list_company_contacts_page_for_viewer(
        &self,
        _: &Uuid,
        _: &Uuid,
        _: bool,
        _: Option<&str>,
        _: &CrmCompanyContactsQuery,
    ) -> Result<CrmCompanyContactsPage, CrmError> {
        unimplemented!()
    }
    async fn get_contact_for_team_for_viewer(
        &self,
        _: &Uuid,
        _: &Uuid,
        _: bool,
        _: Option<&str>,
    ) -> Result<Option<CrmContact>, CrmError> {
        unimplemented!()
    }
    async fn get_contact_detail_for_team_for_viewer(
        &self,
        _: &Uuid,
        _: &Uuid,
        _: bool,
        _: Option<&str>,
    ) -> Result<Option<CrmContactDetail>, CrmError> {
        unimplemented!()
    }
    async fn search_contacts_for_team_for_viewer(
        &self,
        _: &Uuid,
        _: &str,
        _: i64,
        _: bool,
        _: Option<&str>,
    ) -> Result<Vec<CrmContact>, CrmError> {
        unimplemented!()
    }
    async fn list_contacts_sharing_addresses_for_viewer(
        &self,
        _: &Uuid,
        _: &Uuid,
        _: i64,
        _: Option<&str>,
    ) -> Result<Vec<crm_core::model::SharedAddressContact>, CrmError> {
        unimplemented!()
    }
    async fn get_contact_by_email_for_team(
        &self,
        _: &Uuid,
        _: &str,
        _: bool,
        _: Option<&str>,
    ) -> Result<Option<CrmContact>, CrmError> {
        unimplemented!()
    }
    async fn get_company_by_domain_for_team(
        &self,
        _: &Uuid,
        _: &str,
        _: bool,
        _: Option<&str>,
    ) -> Result<Option<CrmCompanyWithContacts>, CrmError> {
        unimplemented!()
    }
    async fn find_visible_company_ids_by_domains(
        &self,
        _: &Uuid,
        _: &[String],
        _: Option<&str>,
    ) -> Result<std::collections::HashMap<String, Uuid>, CrmError> {
        unimplemented!()
    }
    async fn get_company_for_team_for_viewer(
        &self,
        _: &Uuid,
        _: &Uuid,
        _: bool,
        _: bool,
        _: Option<&str>,
    ) -> Result<Option<CrmCompanyWithContacts>, CrmError> {
        unimplemented!()
    }
    async fn get_team_settings(&self, _: &Uuid) -> Result<CrmTeamSettings, CrmError> {
        Ok(CrmTeamSettings::default())
    }
    async fn update_team_settings(
        &self,
        _: &Uuid,
        _: &CrmTeamSettingsPatch,
    ) -> Result<CrmTeamSettings, CrmError> {
        unimplemented!()
    }
}
