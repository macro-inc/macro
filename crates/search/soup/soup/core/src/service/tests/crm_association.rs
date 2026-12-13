//! CRM associations through the Soup service: authorization, the resolved
//! source constraints, and the cursor contract.
use super::*;
use crate::models::{CrmPropertyEdge, DynamicSort};
use channels_core::models::{MessageParent, ReferenceSource, ReferenceTarget, ReferencingMessage};
use crm_core::{
    association::{CrmAssociation, CrmRecordAssociation},
    auth::{CrmCompanyReceipt, CrmContactReceipt, CrmTeamReceipt},
    companies_repo::{CrmCompanyHiddenFilter, CrmCompanyListSort, CrmCompanySoupCursor},
    email_privacy::{
        EmailContributionConsent, EmailContributionMailbox, EmailPrivacyChange,
        EmailPrivacyService, EmailPrivacySettings,
    },
    model::{
        CrmCompanyForSoup, CrmCompanyWithContacts, CrmContact, CrmContactDetail, CrmError,
        CrmScopePrecheck, CrmTeamSettings, CrmTeamSettingsPatch, DepopulateContactOutcome,
    },
};
use entity_access_core::models::{
    BotId, BotReceiptScope, EditAccessLevel, Entity, EntityAccessAuth, EntityPermission,
    EntityType as AccessEntityType, TeamRole, ViewAccessLevel,
};
use item_filters::ast::{crm_association::CrmAssociation as Record, document::DocumentLiteral};
use properties_types::EntityType as PropertyEntityType;

const USER: &str = "macro|test@example.com";
pub(super) const COMPANY: Uuid = Uuid::from_u128(0xc0);
pub(super) const CONTACT: Uuid = Uuid::from_u128(0xc1);
pub(super) const SIBLING_CONTACT: Uuid = Uuid::from_u128(0xc2);
const CHANNEL: Uuid = Uuid::from_u128(0xc4a);

/// Resolves the company to its two contacts; any other record is not visible.
/// The activity scope has one domain and one address, and one property edge
/// per item kind ([`ACTIVITY_EDGES`]); its calls are recorded, and the access
/// each edges read was given.
#[derive(Clone, Default)]
pub(super) struct FakeCrm {
    activity_calls: Arc<Mutex<Vec<ActivityCall>>>,
    edge_access: Arc<Mutex<Vec<Option<EdgeAccess>>>>,
    /// Every company listing returns these, and records its order, cursor, and hidden filter.
    companies: Vec<CrmCompanyForSoup>,
    company_listings: Arc<Mutex<Vec<(CrmCompanyListSort, Option<CrmCompanySoupCursor>)>>>,
    company_hidden_filters: Arc<Mutex<Vec<CrmCompanyHiddenFilter>>>,
}

/// The team a receipt grants, and the scope of the bot holding it.
type EdgeAccess = (Uuid, Option<BotReceiptScope>);

#[derive(Debug, Clone, PartialEq, Eq)]
enum ActivityCall {
    Participants,
    Edges(Vec<PropertyEntityType>),
}

const ACTIVITY_DOCUMENT: Uuid = Uuid::from_u128(0xad);
const ACTIVITY_TASK: Uuid = Uuid::from_u128(0xa7);
const ACTIVITY_CALL: Uuid = Uuid::from_u128(0xac);
const ACTIVITY_CHAT: Uuid = Uuid::from_u128(0xa1);
const ACTIVITY_EDGES: [(PropertyEntityType, Uuid); 4] = [
    (PropertyEntityType::Document, ACTIVITY_DOCUMENT),
    (PropertyEntityType::Task, ACTIVITY_TASK),
    (PropertyEntityType::CallRecord, ACTIVITY_CALL),
    (PropertyEntityType::Chat, ACTIVITY_CHAT),
];

impl EmailPrivacyService for FakeCrm {
    async fn email_consent(
        &self,
        _: &CrmTeamReceipt<MemberTeamRole>,
        _: Option<Uuid>,
    ) -> Result<EmailContributionConsent, CrmError> {
        panic!("unexpected email_consent call")
    }

    async fn excluded_email_threads(
        &self,
        _: &CrmTeamReceipt<MemberTeamRole>,
        _: Option<Uuid>,
        _: Option<Uuid>,
    ) -> Result<crm_core::email_privacy::ExcludedEmailThreads, CrmError> {
        panic!("unexpected excluded_email_threads call")
    }

    async fn contribution_mailbox(
        &self,
        _: Uuid,
        _: &str,
    ) -> Result<Option<EmailContributionMailbox>, CrmError> {
        panic!("unexpected contribution_mailbox call")
    }

    async fn email_privacy(
        &self,
        _: &CrmTeamReceipt<MemberTeamRole>,
    ) -> Result<EmailPrivacySettings, CrmError> {
        panic!("unexpected email_privacy call")
    }

    async fn change_email_privacy(
        &self,
        _: &CrmTeamReceipt<MemberTeamRole>,
        _: &crm_core::email_policy_api::EmailPolicyActor,
        _: EmailPrivacyChange,
    ) -> Result<EmailPrivacySettings, CrmError> {
        panic!("unexpected change_email_privacy call")
    }
}

impl CrmService for FakeCrm {
    async fn phone_numbers_enabled(&self) -> Result<bool, CrmError> {
        Ok(false)
    }

    async fn set_contact_phones(
        &self,
        _: &crm_core::auth::CrmContactReceipt<entity_access_core::models::ViewAccessLevel>,
        _: &[String],
    ) -> Result<crm_core::model::CrmContact, crm_core::model::CrmError> {
        Err(crm_core::model::CrmError::CrmDisabledForTeam)
    }
    async fn append_contact_phones(
        &self,
        _: &crm_core::auth::CrmContactReceipt<entity_access_core::models::ViewAccessLevel>,
        _: &[String],
    ) -> Result<crm_core::model::CrmContact, crm_core::model::CrmError> {
        Err(crm_core::model::CrmError::CrmDisabledForTeam)
    }
    async fn import_contact_phones(
        &self,
        _: &crm_core::auth::CrmTeamReceipt<entity_access_core::models::MemberTeamRole>,
        _: &[(uuid::Uuid, crm_core::contact_phones::PhoneNumber)],
    ) -> Result<u64, crm_core::model::CrmError> {
        Err(crm_core::model::CrmError::CrmDisabledForTeam)
    }

    async fn current_member_authority(
        &self,
        _: &str,
    ) -> Result<Option<crm_core::companies_repo::CrmMemberAuthority>, CrmError> {
        Ok(None)
    }

    async fn resolve_association(
        &self,
        user_id: &str,
        _access: Option<&CrmTeamReceipt<MemberTeamRole>>,
        record: CrmAssociation,
    ) -> Result<CrmRecordAssociation, CrmError> {
        assert_eq!(user_id, USER);
        match record {
            CrmAssociation::Company(COMPANY) => Ok(CrmRecordAssociation::company(
                COMPANY,
                vec![CONTACT, SIBLING_CONTACT],
            )),
            CrmAssociation::Contact(CONTACT) => Ok(CrmRecordAssociation::contact(CONTACT)),
            CrmAssociation::Activity => {
                self.activity_calls
                    .lock()
                    .unwrap()
                    .push(ActivityCall::Participants);
                Ok(CrmRecordAssociation {
                    domains: vec!["example.com".into()],
                    addresses: vec!["pat@example.org".into()],
                    ..CrmRecordAssociation::default()
                })
            }
            CrmAssociation::Company(_) => Err(CrmError::CompanyNotFoundForTeam),
            CrmAssociation::Contact(_) => Err(CrmError::ContactNotFoundForTeam),
        }
    }

    async fn activity_property_edges(
        &self,
        user_id: &str,
        access: Option<&CrmTeamReceipt<MemberTeamRole>>,
        entity_types: &[PropertyEntityType],
    ) -> Result<Vec<crm_core::association::CrmActivityEdge>, CrmError> {
        assert_eq!(user_id, USER);
        self.edge_access.lock().unwrap().push(access.map(|access| {
            let bot = match access.receipt().auth() {
                EntityAccessAuth::Bot(bot) => Some(bot.scope().clone()),
                _ => None,
            };
            (access.team_id(), bot)
        }));
        self.activity_calls
            .lock()
            .unwrap()
            .push(ActivityCall::Edges(entity_types.to_vec()));
        Ok(ACTIVITY_EDGES
            .into_iter()
            .filter(|(entity_type, _)| entity_types.contains(entity_type))
            .map(|(entity_type, id)| crm_core::association::CrmActivityEdge {
                entity_type,
                entity_id: id.to_string(),
            })
            .collect())
    }

    async fn list_contacts_for_soup(
        &self,
        _user_id: &str,
        _access: Option<&CrmTeamReceipt<MemberTeamRole>>,
        _query: crm_core::contact_listing::CrmContactListQuery,
    ) -> Result<Vec<crm_core::contact_listing::CrmContactForSoup>, CrmError> {
        unimplemented!("FakeCrm.list_contacts_for_soup")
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
        unimplemented!("FakeCrm.populate_contact")
    }

    async fn depopulate_contact(
        &self,
        _team_id: &uuid::Uuid,
        _link_id: &uuid::Uuid,
        _email: &str,
    ) -> Result<DepopulateContactOutcome, CrmError> {
        unimplemented!("FakeCrm.depopulate_contact")
    }

    async fn has_depopulate_target(
        &self,
        _team_id: &uuid::Uuid,
        _email: &str,
    ) -> Result<bool, CrmError> {
        unimplemented!("FakeCrm.has_depopulate_target")
    }

    async fn link_contact_pairs_with_sources(
        &self,
        _pairs: &[(uuid::Uuid, String)],
    ) -> Result<Vec<(uuid::Uuid, String)>, CrmError> {
        unimplemented!("FakeCrm.link_contact_pairs_with_sources")
    }

    async fn depopulate_link_in_team(
        &self,
        _team_id: &uuid::Uuid,
        _link_id: &uuid::Uuid,
    ) -> Result<(), CrmError> {
        unimplemented!("FakeCrm.depopulate_link_in_team")
    }

    async fn get_team_id_for_user(&self, _macro_id: &str) -> Result<Option<uuid::Uuid>, CrmError> {
        unimplemented!("FakeCrm.get_team_id_for_user")
    }

    async fn create_company_with_request_id(
        &self,
        _access: &CrmTeamReceipt<MemberTeamRole>,
        _company: crm_core::service::NewCompany<'_>,
        _id: Option<uuid::Uuid>,
    ) -> Result<CrmCompanyWithContacts, CrmError> {
        unimplemented!("FakeCrm.create_company")
    }

    async fn create_contact_with_request_id(
        &self,
        _access: &CrmCompanyReceipt<ViewAccessLevel>,
        _contact: crm_core::service::NewContact<'_>,
        _id: Option<uuid::Uuid>,
    ) -> Result<CrmContact, CrmError> {
        unimplemented!("FakeCrm.create_contact")
    }

    async fn create_contact_with_domain_company(
        &self,
        _access: &CrmTeamReceipt<MemberTeamRole>,
        _name: &str,
        _email: &str,
    ) -> Result<CrmContact, CrmError> {
        unimplemented!("FakeCrm.create_contact_with_domain_company")
    }

    async fn set_email_sync(
        &self,
        _access: &CrmCompanyReceipt<EditAccessLevel>,
        _email_sync: bool,
    ) -> Result<(), CrmError> {
        unimplemented!("FakeCrm.set_email_sync")
    }

    async fn set_company_hidden(
        &self,
        _access: &CrmCompanyReceipt<EditAccessLevel>,
        _hidden: bool,
    ) -> Result<(), CrmError> {
        unimplemented!("FakeCrm.set_company_hidden")
    }

    async fn set_company_logo(
        &self,
        _: &CrmCompanyReceipt<ViewAccessLevel>,
        _: crm_core::company_logo::CompanyLogoUpdate,
    ) -> Result<(), CrmError> {
        panic!("unexpected set_company_logo call")
    }

    async fn set_company_name(
        &self,
        _access: &CrmCompanyReceipt<ViewAccessLevel>,
        _name: &str,
    ) -> Result<(), CrmError> {
        unimplemented!("FakeCrm.set_company_name")
    }

    async fn set_contact_hidden(
        &self,
        _access: &CrmContactReceipt<EditAccessLevel>,
        _hidden: bool,
    ) -> Result<(), CrmError> {
        unimplemented!("FakeCrm.set_contact_hidden")
    }

    async fn set_contact_email(
        &self,
        _access: &crm_core::auth::CrmContactReceipt<entity_access_core::models::EditAccessLevel>,
        _email: &str,
    ) -> Result<crm_core::model::CrmContact, CrmError> {
        Err(CrmError::ContactNotFoundForTeam)
    }

    async fn set_contact_company(
        &self,
        _access: &crm_core::auth::CrmContactReceipt<entity_access_core::models::EditAccessLevel>,
        _company_id: uuid::Uuid,
    ) -> Result<crm_core::model::CrmContact, CrmError> {
        Err(CrmError::ContactNotFoundForTeam)
    }

    async fn add_contact_email(
        &self,
        _access: &crm_core::auth::CrmContactReceipt<entity_access_core::models::EditAccessLevel>,
        _email: &str,
    ) -> Result<crm_core::model::CrmContact, CrmError> {
        Err(CrmError::ContactNotFoundForTeam)
    }

    async fn remove_contact_email(
        &self,
        _access: &crm_core::auth::CrmContactReceipt<entity_access_core::models::EditAccessLevel>,
        _email: &str,
    ) -> Result<crm_core::model::CrmContact, CrmError> {
        Err(CrmError::ContactNotFoundForTeam)
    }

    async fn add_company_domain(
        &self,
        _access: &crm_core::auth::CrmCompanyReceipt<entity_access_core::models::EditAccessLevel>,
        _domain: &str,
    ) -> Result<crm_core::model::CrmCompanyWithContacts, CrmError> {
        Err(CrmError::CompanyNotFoundForTeam)
    }

    async fn remove_company_domain(
        &self,
        _access: &crm_core::auth::CrmCompanyReceipt<entity_access_core::models::EditAccessLevel>,
        _domain: &str,
    ) -> Result<crm_core::model::CrmCompanyWithContacts, CrmError> {
        Err(CrmError::CompanyNotFoundForTeam)
    }

    async fn unlink_contact_company(
        &self,
        _access: &crm_core::auth::CrmContactReceipt<entity_access_core::models::EditAccessLevel>,
    ) -> Result<crm_core::model::CrmContact, CrmError> {
        Err(CrmError::ContactNotFoundForTeam)
    }

    async fn set_contact_name(
        &self,
        _access: &CrmContactReceipt<ViewAccessLevel>,
        _name: &str,
    ) -> Result<(), CrmError> {
        unimplemented!("FakeCrm.set_contact_name")
    }

    async fn set_contact_linkedin(
        &self,
        _access: &CrmContactReceipt<ViewAccessLevel>,
        _url: Option<&str>,
    ) -> Result<CrmContact, CrmError> {
        unimplemented!("FakeCrm.set_contact_linkedin")
    }

    async fn set_contact_role(
        &self,
        _access: &CrmContactReceipt<ViewAccessLevel>,
        _role: Option<&str>,
    ) -> Result<CrmContact, CrmError> {
        unimplemented!("FakeCrm.set_contact_role")
    }

    async fn crm_scope_precheck(
        &self,
        _access: &CrmTeamReceipt<MemberTeamRole>,
        _domains: &[String],
        _addresses: &[String],
    ) -> Result<CrmScopePrecheck, CrmError> {
        unimplemented!("FakeCrm.crm_scope_precheck")
    }

    async fn list_companies_for_soup(
        &self,
        _access: &CrmTeamReceipt<MemberTeamRole>,
        _user_id: &str,
        _company_ids: &[uuid::Uuid],
        hidden: CrmCompanyHiddenFilter,
        _search: Option<&str>,
        sort: CrmCompanyListSort,
        cursor: Option<CrmCompanySoupCursor>,
        _limit: i64,
    ) -> Result<Vec<CrmCompanyForSoup>, CrmError> {
        self.company_listings.lock().unwrap().push((sort, cursor));
        self.company_hidden_filters.lock().unwrap().push(hidden);
        Ok(self.companies.clone())
    }

    async fn list_contacts_for_company(
        &self,
        _access: &CrmCompanyReceipt<ViewAccessLevel>,
    ) -> Result<Vec<CrmContact>, CrmError> {
        unimplemented!("FakeCrm.list_contacts_for_company")
    }

    async fn list_company_contacts_page(
        &self,
        _access: &CrmCompanyReceipt<ViewAccessLevel>,
        _query: crm_core::model::CrmCompanyContactsQuery,
    ) -> Result<crm_core::model::CrmCompanyContactsPage, CrmError> {
        unimplemented!("FakeCrm.list_company_contacts_page")
    }

    async fn get_contact_for_team(
        &self,
        _access: &CrmContactReceipt<ViewAccessLevel>,
    ) -> Result<Option<CrmContactDetail>, CrmError> {
        unimplemented!("FakeCrm.get_contact_for_team")
    }

    async fn search_contacts(
        &self,
        _access: &CrmTeamReceipt<MemberTeamRole>,
        _query: &str,
        _limit: u16,
    ) -> Result<Vec<CrmContact>, CrmError> {
        unimplemented!("FakeCrm.search_contacts")
    }

    async fn list_contacts_sharing_addresses(
        &self,
        _access: &CrmContactReceipt<ViewAccessLevel>,
    ) -> Result<Vec<crm_core::model::SharedAddressContact>, CrmError> {
        unimplemented!("FakeCrm.list_contacts_sharing_addresses")
    }

    async fn get_contact_by_email(
        &self,
        _access: &CrmTeamReceipt<MemberTeamRole>,
        _email: &str,
    ) -> Result<Option<CrmContact>, CrmError> {
        unimplemented!("FakeCrm.get_contact_by_email")
    }

    async fn get_company_by_domain(
        &self,
        _access: &CrmTeamReceipt<MemberTeamRole>,
        _domain: &str,
    ) -> Result<Option<CrmCompanyWithContacts>, CrmError> {
        unimplemented!("FakeCrm.get_company_by_domain")
    }

    async fn resolve_visible_company_domains(
        &self,
        _access: &CrmTeamReceipt<MemberTeamRole>,
        _domains: &[String],
    ) -> Result<std::collections::HashMap<String, uuid::Uuid>, CrmError> {
        unimplemented!("FakeCrm.resolve_visible_company_domains")
    }

    async fn get_company_for_team(
        &self,
        _access: &CrmCompanyReceipt<ViewAccessLevel>,
        _include_contacts: bool,
    ) -> Result<Option<CrmCompanyWithContacts>, CrmError> {
        unimplemented!("FakeCrm.get_company_for_team")
    }

    async fn preview_records(
        &self,
        _user_id: &str,
        _company_ids: &[uuid::Uuid],
        _contact_ids: &[uuid::Uuid],
    ) -> Result<crm_core::previews::CrmPreviews, CrmError> {
        unimplemented!("FakeCrm.preview_records")
    }

    async fn get_team_settings(
        &self,
        _access: &CrmTeamReceipt<MemberTeamRole>,
    ) -> Result<CrmTeamSettings, CrmError> {
        unimplemented!("FakeCrm.get_team_settings")
    }

    async fn update_team_settings(
        &self,
        _access: &CrmTeamReceipt<MemberTeamRole>,
        _patch: CrmTeamSettingsPatch,
    ) -> Result<CrmTeamSettings, CrmError> {
        unimplemented!("FakeCrm.update_team_settings")
    }

    async fn create_team_contact_with_request_id(
        &self,
        _access: &CrmTeamReceipt<MemberTeamRole>,
        _contact: crm_core::service::NewContact<'_>,
        _id: Option<uuid::Uuid>,
    ) -> Result<CrmContact, CrmError> {
        unimplemented!("FakeCrm.create_team_contact")
    }

    async fn list_blocked_domains(
        &self,
        _access: &CrmTeamReceipt<MemberTeamRole>,
    ) -> Result<Vec<crm_core::model::CrmBlockedDomain>, CrmError> {
        unimplemented!("FakeCrm.list_blocked_domains")
    }

    async fn set_domain_blocked(
        &self,
        _access: &CrmTeamReceipt<MemberTeamRole>,
        _domain: &str,
        _blocked: bool,
    ) -> Result<String, CrmError> {
        unimplemented!("FakeCrm.set_domain_blocked")
    }
}

/// Reference edges keyed by target: a document mentioning the sibling
/// contact, a channel reply mentioning the contact, and a document
/// mentioning the company.
#[derive(Clone, Default)]
pub(super) struct ReferencingComms {
    pub(super) targets: Arc<Mutex<Vec<Vec<ReferenceTarget>>>>,
    thread_filters: Arc<Mutex<Vec<String>>>,
}

impl ChannelListService for ReferencingComms {
    async fn get_channels(
        &self,
        _req: GetChannelsRequest,
    ) -> Result<Vec<channels_core::models::ChannelWithLatest>, Report> {
        Ok(Vec::new())
    }

    async fn get_activities(
        &self,
        _user: MacroUserIdStr<'_>,
    ) -> Result<Vec<channels_core::models::Activity>, Report> {
        Ok(Vec::new())
    }

    async fn get_thread_messages(
        &self,
        req: GetThreadReplyRowsRequest,
    ) -> Result<Vec<ChannelMessage>, Report> {
        self.thread_filters
            .lock()
            .unwrap()
            .push(serde_json::to_string(req.query.filter()).unwrap());
        Ok(Vec::new())
    }

    async fn get_reference_sources(
        &self,
        targets: &[ReferenceTarget],
    ) -> Result<Vec<ReferenceSource>, Report> {
        self.targets.lock().unwrap().push(targets.to_vec());
        Ok(targets
            .iter()
            .flat_map(
                |target| match (target.entity_type.as_str(), target.entity_id.as_str()) {
                    ("crm_company", id) if id == COMPANY.to_string() => {
                        vec![ReferenceSource::Document(Uuid::from_u128(1).to_string())]
                    }
                    ("crm_contact", id) if id == CONTACT.to_string() => {
                        vec![ReferenceSource::Message(ReferencingMessage {
                            message_id: Uuid::from_u128(0x51),
                            thread_id: Some(Uuid::from_u128(0x50)),
                            parent: MessageParent::Channel(CHANNEL),
                        })]
                    }
                    ("crm_contact", id) if id == SIBLING_CONTACT.to_string() => {
                        vec![ReferenceSource::Document(Uuid::from_u128(2).to_string())]
                    }
                    _ => Vec::new(),
                },
            )
            .collect())
    }

    async fn get_names(
        &self,
        _names: std::collections::HashSet<MacroUserIdStr<'_>>,
    ) -> Result<Vec<channels_core::models::UserName>, Report> {
        Ok(Vec::new())
    }
}

fn request(filters: EntityFilterAst) -> SoupRequest<EntityFilterAst> {
    SoupRequest {
        soup_type: SoupType::Expanded,
        limit: 1,
        cursor: SoupQuery::new_sort_simple(SimpleSortMethod::UpdatedAt, filters),
        sort_direction: SoupSortDirection::Desc,
        user: MacroUserIdStr::parse_from_str(USER).unwrap(),
        email_preview_view: PreviewView::default(),
        link_ids: vec![],
    }
}

type Service = SoupImpl<
    MockSoupRepo,
    FrecencyQueryServiceImpl<MockFrecencyStorage>,
    NoopEmailPreviewService,
    ReferencingComms,
    NoopCallRecordQueryService,
    FakeCrm,
    NoopPullRequestListing,
>;

fn service(repo: MockSoupRepo, comms: ReferencingComms) -> Service {
    service_with(repo, comms, FakeCrm::default())
}

fn service_with(repo: MockSoupRepo, comms: ReferencingComms, crm: FakeCrm) -> Service {
    SoupImpl::new(
        repo,
        FrecencyQueryServiceImpl::new(MockFrecencyStorage::new()),
        NoopEmailPreviewService,
        comms,
        NoopCallRecordQueryService,
        crm,
        NoopPullRequestListing,
    )
}

fn document_ids(expr: &Expr<DocumentLiteral>) -> Vec<Uuid> {
    match expr {
        Expr::Literal(DocumentLiteral::Id(id)) => vec![*id],
        Expr::Or(a, b) => [document_ids(a), document_ids(b)].concat(),
        Expr::And(a, _) => document_ids(a),
        other => panic!("unexpected document filter {other:?}"),
    }
}

#[tokio::test]
async fn company_scope_matches_properties_and_references_of_its_contacts() {
    let comms = ReferencingComms::default();
    let mut repo = MockSoupRepo::new();
    repo.expect_crm_property_edges().times(1).returning(
        |companies, contacts, entity_types, custom_task_properties| {
            assert_eq!(companies, [COMPANY]);
            assert_eq!(contacts, [CONTACT, SIBLING_CONTACT]);
            assert!(entity_types.contains(&PropertyEntityType::Document));
            assert!(entity_types.contains(&PropertyEntityType::Task));
            assert!(custom_task_properties);
            // A contact-only task: Contacts property without Companies.
            Box::pin(async {
                Ok(vec![
                    CrmPropertyEdge {
                        entity_type: PropertyEntityType::Task,
                        entity_id: Uuid::from_u128(3).to_string(),
                    },
                    CrmPropertyEdge {
                        entity_type: PropertyEntityType::Document,
                        entity_id: Uuid::from_u128(1).to_string(),
                    },
                ])
            })
        },
    );
    repo.expect_expanded_generic_cursor_soup()
        .times(1)
        .returning(|request| {
            let SimpleSortQuery::ItemsFilter(query) = request.cursor else {
                panic!("filtered query")
            };
            let filter = query.filter();
            assert_eq!(filter.crm_association, None);
            let mut documents = document_ids(filter.document_filter.as_deref().unwrap());
            documents.sort();
            // Property-linked, company-mentioning, and contact-mentioning
            // documents, once each.
            assert_eq!(documents, [1, 2, 3].map(Uuid::from_u128));
            Box::pin(async {
                Ok(vec![SoupItem::Document(soup_document_uuid_with_updated(
                    Uuid::from_u128(3),
                    DateTime::default(),
                ))])
            })
        });
    let filters = EntityFilterAst {
        crm_association: Some(Record::Company(COMPANY)),
        ..Default::default()
    };
    let page = service(repo, comms.clone())
        .get_user_soup(request(filters.clone()), None)
        .await
        .unwrap()
        .into_simple()
        .unwrap();

    assert_eq!(page.items.len(), 1);
    // The reply's thread root is the channel row; channels and calls with no
    // association are pruned before their domains are asked.
    assert_eq!(
        *comms.thread_filters.lock().unwrap(),
        vec![format!(
            r#"{{"l":{{"ThreadId":"{}"}}}}"#,
            Uuid::from_u128(0x50)
        )]
    );
    assert_eq!(comms.targets.lock().unwrap()[0].len(), 3);
    // The cursor carries the record, not the resolved ids, so the next page
    // re-authorizes it.
    let cursor: CursorWithValAndFilter<String, SimpleSortMethod, EntityFilterAst> =
        page.next_cursor.unwrap().decode_json().unwrap();
    assert_eq!(
        serde_json::to_value(cursor.filter).unwrap(),
        serde_json::to_value(filters).unwrap()
    );
}

#[tokio::test]
async fn contact_scope_excludes_company_only_and_sibling_items() {
    let comms = ReferencingComms::default();
    let mut repo = MockSoupRepo::new();
    repo.expect_crm_property_edges().times(1).returning(
        |companies, contacts, entity_types, custom_task_properties| {
            assert!(companies.is_empty());
            assert_eq!(contacts, [CONTACT]);
            assert!(entity_types.contains(&PropertyEntityType::Task));
            assert!(custom_task_properties);
            Box::pin(async { Ok(Vec::new()) })
        },
    );
    repo.expect_expanded_generic_cursor_soup()
        .times(1)
        .returning(|request| {
            let SimpleSortQuery::ItemsFilter(query) = request.cursor else {
                panic!("filtered query")
            };
            // Only a channel reply mentions the contact, so the document
            // source is pinned to nothing.
            assert_eq!(
                document_ids(query.filter().document_filter.as_deref().unwrap()),
                [Uuid::nil()]
            );
            Box::pin(async { Ok(Vec::new()) })
        });
    service(repo, comms.clone())
        .get_user_soup(
            request(EntityFilterAst {
                crm_association: Some(Record::Contact(CONTACT)),
                ..Default::default()
            }),
            None,
        )
        .await
        .unwrap();
    assert_eq!(
        *comms.targets.lock().unwrap(),
        vec![vec![ReferenceTarget {
            entity_type: "crm_contact".into(),
            entity_id: CONTACT.to_string(),
        }]]
    );
}

#[tokio::test]
async fn invisible_records_fail_before_any_source_query() {
    let comms = ReferencingComms::default();
    for record in [
        Record::Company(Uuid::from_u128(0xdead)),
        Record::Contact(Uuid::from_u128(0xbeef)),
    ] {
        // The repo has no expectations: touching it would panic.
        let result = service(MockSoupRepo::new(), comms.clone())
            .get_user_soup(
                request(EntityFilterAst {
                    crm_association: Some(record),
                    ..Default::default()
                }),
                None,
            )
            .await;
        assert_matches!(result, Err(SoupErr::CrmRecordNotFound));
    }
    // A document literal naming an invisible record is denied the same way.
    let result = service(MockSoupRepo::new(), comms.clone())
        .get_user_soup(
            request(EntityFilterAst {
                document_filter: Some(Arc::new(Expr::val(DocumentLiteral::CrmAssociated(
                    Record::Company(Uuid::from_u128(0xdead)),
                )))),
                ..Default::default()
            }),
            None,
        )
        .await;
    assert_matches!(result, Err(SoupErr::CrmRecordNotFound));
    assert!(comms.targets.lock().unwrap().is_empty());
}

#[tokio::test]
async fn associations_require_a_timestamp_sort() {
    let filters = EntityFilterAst {
        crm_association: Some(Record::Company(COMPANY)),
        ..Default::default()
    };
    for cursor in [
        SoupQuery::new_sort_frecency(Frecency, filters.clone()),
        SoupQuery::new_sort_touched(filters.clone()),
        SoupQuery::new_sort_notified(filters.clone()),
    ] {
        let mut request = request(filters.clone());
        request.cursor = cursor;
        let result = service(MockSoupRepo::new(), ReferencingComms::default())
            .get_user_soup(request, None)
            .await;
        assert_matches!(result, Err(SoupErr::AstErr(_)));
    }
}

#[tokio::test]
async fn associations_require_an_expanded_query() {
    let company = Record::Company(COMPANY);
    let comms = ReferencingComms::default();
    for filters in [
        EntityFilterAst {
            crm_association: Some(company),
            ..Default::default()
        },
        EntityFilterAst {
            document_filter: Some(Arc::new(Expr::val(DocumentLiteral::CrmAssociated(company)))),
            ..Default::default()
        },
    ] {
        let mut request = request(filters);
        request.soup_type = SoupType::UnExpanded;
        // The repo has no expectations, so an edge or candidate read panics.
        let result = service(MockSoupRepo::new(), comms.clone())
            .get_user_soup(request, None)
            .await;
        assert_matches!(result, Err(SoupErr::AstErr(_)));
    }
    assert!(comms.targets.lock().unwrap().is_empty());
}

/// Runs a Sales view (`crm_association::test::sales_view`) through the
/// service, checks the filter its candidate query receives, and returns what
/// it read of the activity scope.
async fn sales_view_reads(
    filters: EntityFilterAst,
    check: impl Fn(&EntityFilterAst) + Send + 'static,
) -> Vec<ActivityCall> {
    let crm = FakeCrm::default();
    let mut repo = MockSoupRepo::new();
    repo.expect_expanded_generic_cursor_soup()
        .times(1)
        .returning(move |request| {
            let SimpleSortQuery::ItemsFilter(query) = request.cursor else {
                panic!("filtered query")
            };
            assert_eq!(query.filter().crm_association, None);
            check(query.filter());
            Box::pin(async { Ok(Vec::new()) })
        });
    service_with(repo, ReferencingComms::default(), crm.clone())
        .get_user_soup(request(filters), None)
        .await
        .unwrap();
    crm.activity_calls.lock().unwrap().clone()
}

fn sales_view(tab: &str) -> EntityFilterAst {
    use crate::service::crm_association::test::{ast, sales_view};
    ast(sales_view(tab))
}

#[tokio::test]
async fn sales_tasks_read_only_document_and_task_edges() {
    let calls = sales_view_reads(sales_view("tasks"), |filter| {
        let mut documents = document_ids(filter.document_filter.as_deref().unwrap());
        documents.sort();
        assert_eq!(documents, [ACTIVITY_TASK, ACTIVITY_DOCUMENT]);
    })
    .await;
    assert_eq!(
        calls,
        [ActivityCall::Edges(vec![
            PropertyEntityType::Document,
            PropertyEntityType::Task
        ])]
    );
}

#[tokio::test]
async fn sales_calls_read_only_call_edges() {
    use item_filters::ast::call::CallLiteral;
    let calls = sales_view_reads(sales_view("calls"), |filter| {
        assert_matches!(
            filter.call_filter.as_deref(),
            Some(Expr::Literal(CallLiteral::CallId(id))) if *id == ACTIVITY_CALL
        );
    })
    .await;
    assert_eq!(
        calls,
        [ActivityCall::Edges(vec![PropertyEntityType::CallRecord])]
    );
}

#[tokio::test]
async fn sales_email_reads_only_participants() {
    use item_filters::ast::email::{Email, EmailLiteral};
    let calls = sales_view_reads(sales_view("email"), |filter| {
        let tree = serde_json::to_string(&filter.email_filter.tree).unwrap();
        for literal in [
            EmailLiteral::Sender(Email::Domain("example.com".into())),
            EmailLiteral::Bcc(Email::Domain("example.com".into())),
        ] {
            let literal = serde_json::to_string(&literal).unwrap();
            assert!(tree.contains(&literal), "{tree} names {literal}");
        }
        assert!(tree.contains("pat@example.org"), "{tree}");
        // No edge was read, so every property-matched source is pinned.
        assert_eq!(
            document_ids(filter.document_filter.as_deref().unwrap()),
            [Uuid::nil()]
        );
    })
    .await;
    // The edge call only authorizes the scope: it names no item kind.
    assert_eq!(
        calls,
        [ActivityCall::Participants, ActivityCall::Edges(Vec::new())]
    );
}

#[tokio::test]
async fn activity_with_database_rows_takes_the_record_path() {
    let mut filters = sales_view("tasks");
    filters.database_row_filter = Some(Arc::new(Expr::val(
        item_filters::ast::database_row::DatabaseRowLiteral::Include,
    )));
    let crm = FakeCrm::default();
    let mut repo = MockSoupRepo::new();
    repo.expect_crm_property_edges().times(1).returning(
        |companies, contacts, entity_types, custom_task_properties| {
            assert!(companies.is_empty() && contacts.is_empty());
            assert_eq!(
                entity_types,
                [
                    PropertyEntityType::Document,
                    PropertyEntityType::Task,
                    PropertyEntityType::DatabaseRow,
                ]
            );
            // The activity scope matches the built-in properties only.
            assert!(!custom_task_properties);
            Box::pin(async { Ok(Vec::new()) })
        },
    );
    repo.expect_expanded_generic_cursor_soup()
        .times(1)
        .returning(|_| Box::pin(async { Ok(Vec::new()) }));
    service_with(repo, ReferencingComms::default(), crm.clone())
        .get_user_soup(request(filters), None)
        .await
        .unwrap();
    assert_eq!(
        *crm.activity_calls.lock().unwrap(),
        [ActivityCall::Participants]
    );
}

/// The grouped path resolves the activity scope too, under the viewer's own
/// teams: it reads only the edges Sales Tasks lists, and hands the grouped
/// candidate query the resolved ids.
#[tokio::test]
async fn sales_tasks_grouped_reads_only_document_and_task_edges() {
    let crm = FakeCrm::default();
    let mut repo = MockSoupRepo::new();
    repo.expect_expanded_grouped_cursor_soup()
        .times(1)
        .returning(|request| {
            let filter = request.cursor.filter();
            assert_eq!(filter.crm_association, None);
            let mut documents = document_ids(filter.document_filter.as_deref().unwrap());
            documents.sort();
            assert_eq!(documents, [ACTIVITY_TASK, ACTIVITY_DOCUMENT]);
            let tree = serde_json::to_string(filter).unwrap();
            for unread in [ACTIVITY_CALL, ACTIVITY_CHAT] {
                assert!(!tree.contains(&unread.to_string()), "{tree}");
            }
            Box::pin(async { Ok(Vec::<ItemGroupingInfo>::new().into_iter()) })
        });
    let items: Vec<_> = service_with(repo, ReferencingComms::default(), crm.clone())
        .get_user_soup_grouped(GroupedSortRequest {
            limit: 100,
            cursor: Query::Sort(SimpleSortMethod::UpdatedAt.into(), sales_view("tasks")),
            user_id: MacroUserIdStr::parse_from_str(USER).unwrap(),
            grouping: GroupingConfig {
                field: GroupByField::Date,
                group_key: None,
                per_group_limit: Some(100),
            },
        })
        .await
        .unwrap()
        .collect();
    assert!(items.is_empty());
    assert_eq!(
        *crm.activity_calls.lock().unwrap(),
        [ActivityCall::Edges(vec![
            PropertyEntityType::Document,
            PropertyEntityType::Task
        ])]
    );
    assert_eq!(*crm.edge_access.lock().unwrap(), [None]);
}

/// Grouped pages without properties resolve the activity scope the same way.
#[tokio::test]
async fn sales_tasks_grouped_without_properties_resolve_the_activity_scope() {
    let crm = FakeCrm::default();
    let mut repo = MockSoupRepo::new();
    repo.expect_expanded_grouped_cursor_soup()
        .times(1)
        .returning(|request| {
            let filter = request.cursor.filter();
            assert_eq!(filter.crm_association, None);
            let mut documents = document_ids(filter.document_filter.as_deref().unwrap());
            documents.sort();
            assert_eq!(documents, [ACTIVITY_TASK, ACTIVITY_DOCUMENT]);
            Box::pin(async { Ok(Vec::<ItemGroupingInfo>::new().into_iter()) })
        });
    repo.expect_populate_properties().times(0);
    let items: Vec<_> = service_with(repo, ReferencingComms::default(), crm.clone())
        .get_user_soup_grouped_without_properties(GroupedSortRequest {
            limit: 100,
            cursor: Query::Sort(SimpleSortMethod::UpdatedAt.into(), sales_view("tasks")),
            user_id: MacroUserIdStr::parse_from_str(USER).unwrap(),
            grouping: GroupingConfig {
                field: GroupByField::Date,
                group_key: None,
                per_group_limit: Some(100),
            },
        })
        .await
        .unwrap()
        .collect();
    assert!(items.is_empty());
    assert_eq!(
        *crm.activity_calls.lock().unwrap(),
        [ActivityCall::Edges(vec![
            PropertyEntityType::Document,
            PropertyEntityType::Task
        ])]
    );
}

/// A bot's team receipt reaches the edges read, so the CRM service scopes
/// them to the bot's team rather than to the user it acts for.
#[tokio::test]
async fn sales_tasks_pass_a_bots_team_receipt_to_the_edges_read() {
    const TEAM: Uuid = Uuid::from_u128(0x7ea);
    let receipt = EntityAccessReceipt::<MemberTeamRole>::try_new_bot(
        BotId::new_from_uuid(Uuid::from_u128(0xb07)).into_storage_id(),
        BotReceiptScope::Team { team_id: TEAM },
        Entity {
            entity_id: TEAM.to_string(),
            entity_type: AccessEntityType::Team,
        },
        EntityPermission::TeamRole {
            role: TeamRole::Member,
        },
    )
    .unwrap();
    let crm = FakeCrm::default();
    let mut repo = MockSoupRepo::new();
    repo.expect_expanded_generic_cursor_soup()
        .times(1)
        .returning(|_| Box::pin(async { Ok(Vec::new()) }));
    service_with(repo, ReferencingComms::default(), crm.clone())
        .get_user_soup(request(sales_view("tasks")), Some(receipt))
        .await
        .unwrap();
    assert_eq!(
        *crm.edge_access.lock().unwrap(),
        [Some((TEAM, Some(BotReceiptScope::Team { team_id: TEAM })))]
    );
}

fn company(id: Uuid, name: Option<&str>, domain: &str) -> CrmCompanyForSoup {
    let updated_at = DateTime::from_timestamp(1_700_000_000 + id.as_u128() as i64, 0).unwrap();
    CrmCompanyForSoup {
        company: crm_core::model::CrmCompany {
            id,
            team_id: Uuid::from_u128(4),
            email_sync: true,
            hidden: false,
            created_at: updated_at,
            updated_at,
            domains: vec![crm_core::model::CrmDomain {
                id: Uuid::now_v7(),
                company_id: id,
                domain: domain.to_owned(),
                created_at: updated_at,
            }],
        },
        name: name.map(str::to_owned),
        description: None,
        icon_url: None,
        custom_logo_file_id: None,
        viewed_at: None,
        private: false,
    }
}

/// The Companies tab: every other source pinned to the nil id.
fn companies_tab() -> EntityFilterAst {
    EntityFilterAst {
        document_filter: Some(Arc::new(Expr::val(DocumentLiteral::Id(Uuid::nil())))),
        chat_filter: Some(Arc::new(Expr::val(
            item_filters::ast::chat::ChatLiteral::ChatId(Uuid::nil()),
        ))),
        project_filter: Some(Arc::new(Expr::val(
            item_filters::ast::project::ProjectLiteral::ProjectIdSelf(Uuid::nil()),
        ))),
        crm_company_filter: Some(Arc::new(Expr::val(
            item_filters::ast::crm_company::CrmCompanyLiteral::Hidden(false),
        ))),
        ..Default::default()
    }
}

fn name_sorted(
    filters: EntityFilterAst,
    direction: SoupSortDirection,
) -> SoupRequest<EntityFilterAst> {
    SoupRequest {
        limit: 2,
        cursor: SoupQuery::Property(Query::Sort(DynamicSort::name(direction), filters)),
        ..request(EntityFilterAst::default())
    }
}

fn crm_team() -> EntityAccessReceipt<MemberTeamRole> {
    EntityAccessReceipt::dangerously_assert_authenticated_user(
        MacroUserIdStr::parse_from_str(USER).unwrap(),
        &Uuid::from_u128(4).to_string(),
        AccessEntityType::Team,
    )
}

#[tokio::test]
async fn a_crm_tab_name_sort_pages_through_its_crm_listing_by_the_shown_name() {
    let named = Uuid::from_u128(0xa1);
    let unnamed = Uuid::from_u128(0xa2);
    let crm = FakeCrm {
        companies: vec![
            company(named, Some(" Acme "), "acme.example"),
            company(unnamed, None, "bravo.example"),
        ],
        ..FakeCrm::default()
    };
    let mut repo = MockSoupRepo::new();
    // The dynamic query orders other sources; this page reads none.
    repo.expect_expanded_generic_cursor_soup_with_projection()
        .times(0);
    let soup = service_with(repo, ReferencingComms::default(), crm.clone());

    let page = soup
        .get_user_soup(
            name_sorted(companies_tab(), SoupSortDirection::Desc),
            Some(crm_team()),
        )
        .await
        .unwrap();
    let SoupOutput::Property(page) = page else {
        panic!("a name sort pages as a selected sort");
    };
    let listed: Vec<Uuid> = page.items.iter().map(|item| item.id()).collect();
    assert_eq!(listed, [named, unnamed]);

    // The next page continues after the last company's shown name: its
    // domain, as the CRM listing keys a company without a name.
    let next: CursorWithValAndFilter<String, DynamicSort, EntityFilterAst> =
        page.next_cursor.unwrap().decode_json().unwrap();
    let follow_up = SoupRequest {
        cursor: SoupQuery::Property(Query::Cursor(CursorWithValAndFilter {
            id: Uuid::parse_str(&next.id).unwrap(),
            limit: next.limit,
            val: next.val,
            filter: next.filter,
        })),
        ..name_sorted(companies_tab(), SoupSortDirection::Desc)
    };
    soup.get_user_soup(follow_up, Some(crm_team()))
        .await
        .unwrap();

    let listings = crm.company_listings.lock().unwrap().clone();
    assert_eq!(listings.len(), 2);
    assert_eq!(listings[0].0, CrmCompanyListSort::Name { ascending: false });
    assert!(listings[0].1.is_none());
    let (sort, cursor) = &listings[1];
    assert_eq!(*sort, CrmCompanyListSort::Name { ascending: false });
    let cursor = cursor.as_ref().unwrap();
    assert_eq!(cursor.last_id, unnamed);
    assert_eq!(cursor.last_name.as_deref(), Some("bravo.example"));
    assert_eq!(cursor.last_sort_ts, crm.companies[1].company.updated_at);
}

#[tokio::test]
async fn a_name_sort_over_other_sources_leaves_crm_records_out() {
    let crm = FakeCrm {
        companies: vec![company(Uuid::from_u128(0xa1), Some("Acme"), "acme.example")],
        ..FakeCrm::default()
    };
    let mut repo = MockSoupRepo::new();
    repo.expect_expanded_generic_cursor_soup_with_projection()
        .times(1)
        .returning(|_| Box::pin(async { Ok(Vec::new()) }));
    let soup = service_with(repo, ReferencingComms::default(), crm.clone());
    // Documents stay in: one SQL statement must order every name.
    let filters = EntityFilterAst {
        document_filter: None,
        ..companies_tab()
    };

    let page = soup
        .get_user_soup(
            name_sorted(filters, SoupSortDirection::Asc),
            Some(crm_team()),
        )
        .await
        .unwrap();

    assert!(page.into_items().is_empty());
    assert!(crm.company_listings.lock().unwrap().is_empty());
}

#[tokio::test]
async fn favorites_and_crm_association_clamp_company_id_lookups_to_visible_only() {
    struct StaticFavorites(Vec<entity_kind::Entity<'static>>);
    impl crate::service::favorites::FavoriteReader for StaticFavorites {
        fn read<'a>(
            &'a self,
            _: &'a MacroUserIdStr<'_>,
        ) -> std::pin::Pin<
            Box<
                dyn std::future::Future<Output = Result<Vec<entity_kind::Entity<'static>>, SoupErr>>
                    + Send
                    + 'a,
            >,
        > {
            let items = self.0.clone();
            Box::pin(async move { Ok(items) })
        }
    }

    let crm = FakeCrm {
        companies: vec![company(COMPANY, Some("Acme"), "acme.example")],
        ..FakeCrm::default()
    };
    let mut repo = MockSoupRepo::new();
    repo.expect_expanded_generic_cursor_soup()
        .returning(|_| Box::pin(async { Ok(Vec::new()) }));
    let mut soup = service_with(repo, ReferencingComms::default(), crm.clone());
    soup.favorites = Some(Arc::new(StaticFavorites(vec![
        EntityType::CrmCompany.with_entity_string(COMPANY.to_string()),
    ])));

    // A plain single-company exact-ID lookup passes IncludeHidden.
    let single = EntityFilterAst {
        crm_company_filter: Some(Arc::new(Expr::val(
            item_filters::ast::crm_company::CrmCompanyLiteral::Id(COMPANY),
        ))),
        ..companies_tab()
    };
    soup.get_user_soup(request(single.clone()), Some(crm_team()))
        .await
        .unwrap();

    // Favorites with an explicit company ID still narrows to VisibleOnly even
    // though `favorites::apply` clears `favorites_only` before request building.
    let fav_single = EntityFilterAst {
        favorites_only: Some(true),
        ..single
    };
    soup.get_user_soup(request(fav_single), Some(crm_team()))
        .await
        .unwrap();

    assert_eq!(
        *crm.company_hidden_filters.lock().unwrap(),
        vec![
            CrmCompanyHiddenFilter::IncludeHidden,
            CrmCompanyHiddenFilter::VisibleOnly,
        ]
    );
}

#[tokio::test]
async fn exact_company_id_lists_keep_include_hidden_across_cursor_pages_and_name_sort() {
    fn balanced_id_or(ids: &[Uuid]) -> Expr<item_filters::ast::crm_company::CrmCompanyLiteral> {
        match ids {
            [only] => Expr::val(item_filters::ast::crm_company::CrmCompanyLiteral::Id(*only)),
            many => {
                let (left, right) = many.split_at(many.len() / 2);
                Expr::or(balanced_id_or(left), balanced_id_or(right))
            }
        }
    }

    let ids: Vec<Uuid> = (1..=25).map(|n| Uuid::from_u128(0x7000 + n)).collect();
    let companies: Vec<CrmCompanyForSoup> = ids
        .iter()
        .enumerate()
        .map(|(idx, &id)| {
            let mut row = company(
                id,
                Some(&format!("Company {:02}", idx + 1)),
                &format!("company-{:02}.example", idx + 1),
            );
            row.company.updated_at =
                DateTime::from_timestamp(1_700_000_000 - (idx as i64) * 60, 0).unwrap();
            row.company.hidden = idx == 24;
            row
        })
        .collect();

    let crm = FakeCrm {
        companies,
        ..FakeCrm::default()
    };
    let mut repo = MockSoupRepo::new();
    repo.expect_expanded_generic_cursor_soup()
        .returning(|_| Box::pin(async { Ok(Vec::new()) }));
    let soup = service_with(repo, ReferencingComms::default(), crm.clone());

    let filters = EntityFilterAst {
        crm_company_filter: Some(Arc::new(balanced_id_or(&ids))),
        ..companies_tab()
    };

    // Page 1 (timestamp sort, limit 20) -> IncludeHidden + next_cursor.
    let page1 = soup
        .get_user_soup(
            SoupRequest {
                limit: 20,
                ..request(filters.clone())
            },
            Some(crm_team()),
        )
        .await
        .unwrap();
    let SoupOutput::Simple(page1) = page1 else {
        panic!("expected simple timestamp page");
    };
    assert_eq!(page1.items.len(), 20);
    let next: CursorWithValAndFilter<String, SimpleSortMethod, EntityFilterAst> =
        page1.next_cursor.unwrap().decode_json().unwrap();

    // Page 2 (timestamp cursor continuation) -> stays IncludeHidden.
    let page2_req = SoupRequest {
        limit: 20,
        cursor: SoupQuery::Simple(SimpleQueryInner(Query::Cursor(CursorWithValAndFilter {
            id: Uuid::parse_str(&next.id).unwrap(),
            limit: next.limit,
            val: next.val,
            filter: next.filter,
        }))),
        ..request(EntityFilterAst::default())
    };
    soup.get_user_soup(page2_req, Some(crm_team()))
        .await
        .unwrap();

    // Name sort page 1 (limit 20) -> IncludeHidden + next_cursor.
    let name_page1 = soup
        .get_user_soup(
            SoupRequest {
                limit: 20,
                ..name_sorted(filters.clone(), SoupSortDirection::Asc)
            },
            Some(crm_team()),
        )
        .await
        .unwrap();
    let SoupOutput::Property(name_page1) = name_page1 else {
        panic!("expected property name-sorted page");
    };
    assert_eq!(name_page1.items.len(), 20);
    let name_next: CursorWithValAndFilter<String, DynamicSort, EntityFilterAst> =
        name_page1.next_cursor.unwrap().decode_json().unwrap();

    // Name sort page 2 (cursor continuation) -> stays IncludeHidden.
    let name_page2_req = SoupRequest {
        limit: 20,
        cursor: SoupQuery::Property(Query::Cursor(CursorWithValAndFilter {
            id: Uuid::parse_str(&name_next.id).unwrap(),
            limit: name_next.limit,
            val: name_next.val,
            filter: name_next.filter,
        })),
        ..name_sorted(EntityFilterAst::default(), SoupSortDirection::Asc)
    };
    soup.get_user_soup(name_page2_req, Some(crm_team()))
        .await
        .unwrap();

    assert_eq!(
        *crm.company_hidden_filters.lock().unwrap(),
        vec![
            CrmCompanyHiddenFilter::IncludeHidden,
            CrmCompanyHiddenFilter::IncludeHidden,
            CrmCompanyHiddenFilter::IncludeHidden,
            CrmCompanyHiddenFilter::IncludeHidden,
        ]
    );
}
