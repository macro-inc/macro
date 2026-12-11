//! GraphQL `soupEntity` and `soup` admin-vs-member archive regression tests
//! wired through the real `SoupImpl` and `CrmServiceImpl` domain services.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};
use crm_core::{
    auth::CrmMemberAccess,
    companies_repo::{
        CompaniesRepository, CrmCompanyHiddenFilter, CrmCompanyListSort, CrmCompanySoupCursor,
    },
    company_metadata_resolver::{CompanyMetadataResolver, DomainResolution},
    contact_listing::{CrmContactForSoup, CrmContactListQuery, CrmContactListScope},
    email_privacy::{
        EmailContributionConsent, EmailContributionMailbox, EmailPrivacyChange,
        EmailPrivacyRepository, EmailPrivacySettings,
    },
    model::{
        CrmCompany, CrmCompanyContactsPage, CrmCompanyContactsQuery, CrmCompanyForSoup,
        CrmCompanyWithContacts, CrmContact, CrmContactDetail, CrmDomain, CrmError,
        CrmScopePrecheck, CrmTeamSettings, CrmTeamSettingsPatch, DepopulateContactOutcome,
        DomainMetadata,
    },
    service::CrmServiceImpl,
};
use entity_access_core::models::{
    AccessError, AccessLevel, BotAccessScope, BotId, CallChannelInfo, EntityAccessReceipt,
    EntityPermission, EntityType, RequiredPermission, TeamRole, UserTeamInfo,
};
use entity_access_core::ports::EntityAccessService;
use entity_kind::EntityType as KindEntityType;
use macro_user_id::user_id::MacroUserId;
use pagination_types::{PaginateOn, PaginatedCursor, SimpleSortMethod};
use properties_types::service::{
    entity_property_with_definition::EntityPropertyWithDefinition,
    property_definition::PropertyDefinition,
    property_definition_with_options::PropertyDefinitionWithOptions,
    property_option::PropertyOption,
};
use soup_core::{
    models::{
        AdvancedSortParams, AttentionCandidate, AttentionCandidateRequest, CrmPropertyEdge,
        GroupedSortRequest, NotifiedEntity, NotifiedSoupRequest, SimpleSortRequest,
        SoupProjectionHydration, SoupPropertiesField, TouchedEntity, TouchedSoupRequest,
        grouping::ItemGroupingInfo,
    },
    ports::SoupRepo,
    service::SoupImpl,
};
use soup_types::item::SoupItem;
use uuid::Uuid;

use super::*;

const TEAM_ID: Uuid = Uuid::from_u128(0x9000);
const OWNER_USER: &str = "macro|owner@example.com";
const ADMIN_USER: &str = "macro|admin@example.com";
const MEMBER_USER: &str = "macro|member@example.com";

mod fakes;
use fakes::*;
mod realtime_viewers;

struct EmptySoupRepo;

impl SoupRepo for EmptySoupRepo {
    type Err = anyhow::Error;
    type GroupedItems = std::vec::IntoIter<ItemGroupingInfo>;

    async fn expanded_generic_cursor_soup<'a>(
        &self,
        _: SimpleSortRequest<'a>,
    ) -> Result<Vec<SoupItem<()>>, Self::Err> {
        Ok(Vec::new())
    }
    async fn expanded_generic_cursor_soup_with_projection<'a>(
        &self,
        _: SimpleSortRequest<'a>,
    ) -> Result<Vec<SoupProjectionHydration>, Self::Err> {
        Ok(Vec::new())
    }
    async fn unexpanded_generic_cursor_soup<'a>(
        &self,
        _: SimpleSortRequest<'a>,
    ) -> Result<Vec<SoupItem<()>>, Self::Err> {
        Ok(Vec::new())
    }
    async fn expanded_soup_by_ids<'a>(
        &self,
        _: AdvancedSortParams<'a>,
    ) -> Result<Vec<SoupItem<()>>, Self::Err> {
        Ok(Vec::new())
    }
    async fn expanded_soup_by_ids_with_projection<'a>(
        &self,
        _: AdvancedSortParams<'a>,
    ) -> Result<Vec<SoupProjectionHydration>, Self::Err> {
        Ok(Vec::new())
    }
    async fn unexpanded_soup_by_ids<'a>(
        &self,
        _: AdvancedSortParams<'a>,
    ) -> Result<Vec<SoupItem<()>>, Self::Err> {
        Ok(Vec::new())
    }
    async fn populate_properties<'a>(
        &self,
        _: MacroUserIdStr<'a>,
        items: Vec<SoupItem<()>>,
    ) -> Result<Vec<SoupItem<SoupPropertiesField>>, Self::Err> {
        Ok(items
            .into_iter()
            .map(|item| item.map_extra(|()| SoupPropertiesField::default()))
            .collect())
    }
    async fn caller_tag_sets<'a>(
        &self,
        _: MacroUserIdStr<'a>,
    ) -> Result<Vec<PropertyDefinitionWithOptions>, Self::Err> {
        Ok(Vec::new())
    }
    async fn expanded_grouped_cursor_soup<'a>(
        &self,
        _: GroupedSortRequest<'a>,
    ) -> Result<Self::GroupedItems, Self::Err> {
        Ok(Vec::new().into_iter())
    }
    async fn touched_soup_page<'a>(
        &self,
        _: TouchedSoupRequest<'a>,
    ) -> Result<Vec<TouchedEntity>, Self::Err> {
        Ok(Vec::new())
    }
    async fn crm_property_edges<'a>(
        &self,
        _: &'a [Uuid],
        _: &'a [Uuid],
        _: &'a [properties_types::EntityType],
        _: bool,
    ) -> Result<Vec<CrmPropertyEdge>, Self::Err> {
        Ok(Vec::new())
    }
    async fn notified_soup_page<'a>(
        &self,
        _: NotifiedSoupRequest<'a>,
    ) -> Result<Vec<NotifiedEntity>, Self::Err> {
        Ok(Vec::new())
    }
    async fn attention_soup_page<'a>(
        &self,
        _: AttentionCandidateRequest<'a>,
    ) -> Result<Vec<AttentionCandidate>, Self::Err> {
        Ok(Vec::new())
    }
    async fn attention_unread_entities<'a>(
        &self,
        _: MacroUserIdStr<'a>,
        _: &'a [entity_kind::EntityType],
        _: u16,
    ) -> Result<Vec<entity_kind::Entity<'static>>, Self::Err> {
        Ok(Vec::new())
    }
}

struct EmptyFrecency;
impl frecency_core::ports::FrecencyQueryService for EmptyFrecency {
    async fn get_frecency_page<'a>(
        &self,
        _: frecency_core::models::FrecencyPageRequest<'a>,
    ) -> Result<frecency_core::models::FrecencyPageResponse, frecency_core::models::FrecencyQueryErr>
    {
        unimplemented!("frecency is unused in CRM archive GraphQL tests")
    }
    async fn get_frecencies_by_ids<'a>(
        &self,
        _: frecency_core::models::FrecencyByIdsRequest<'a>,
    ) -> Result<frecency_core::models::FrecencyPageResponse, frecency_core::models::FrecencyQueryErr>
    {
        unimplemented!("frecency is unused in CRM archive GraphQL tests")
    }
}

struct EmptyEmailPreview;
impl email_core::ports::EmailPreviewServiceReadOnly for EmptyEmailPreview {
    async fn get_email_thread_previews(
        &self,
        _: email_core::models::GetEmailsRequest,
    ) -> Result<
        PaginatedCursor<email_core::models::EnrichedEmailThreadPreview, Uuid, SimpleSortMethod, ()>,
        email_core::models::EmailErr,
    > {
        Ok(
            Option::<email_core::models::EnrichedEmailThreadPreview>::None
                .into_iter()
                .paginate_on(0, SimpleSortMethod::CreatedAt)
                .into_page(),
        )
    }
}

struct EmptyChannels;
impl channels_core::ports::ChannelListService for EmptyChannels {
    async fn get_channels(
        &self,
        _: channels_core::models::GetChannelsRequest,
    ) -> Result<Vec<channels_core::models::ChannelWithLatest>, rootcause::Report> {
        Ok(Vec::new())
    }
    async fn get_activities(
        &self,
        _: MacroUserIdStr<'_>,
    ) -> Result<Vec<channels_core::models::Activity>, rootcause::Report> {
        Ok(Vec::new())
    }
    async fn get_thread_messages(
        &self,
        _: channels_core::models::GetThreadReplyRowsRequest,
    ) -> Result<Vec<channels_core::models::ChannelMessage>, rootcause::Report> {
        Ok(Vec::new())
    }
    async fn get_reference_sources(
        &self,
        _: &[channels_core::models::ReferenceTarget],
    ) -> Result<Vec<channels_core::models::ReferenceSource>, rootcause::Report> {
        Ok(Vec::new())
    }
    async fn get_names(
        &self,
        _: HashSet<MacroUserIdStr<'_>>,
    ) -> Result<Vec<channels_core::models::UserName>, rootcause::Report> {
        Ok(Vec::new())
    }
}

struct EmptyCalls;
impl call_core::ports::CallRecordQueryService for EmptyCalls {
    async fn get_user_call_records(
        &self,
        _: call_core::models::GetCallRecordsRequest,
    ) -> Result<Vec<call_core::models::CallRecord>, call_core::models::CallError> {
        Ok(Vec::new())
    }
    async fn get_call_record_people(
        &self,
        _: Uuid,
    ) -> Result<call_core::models::CallPeople, call_core::models::CallError> {
        Ok(call_core::models::CallPeople::default())
    }
}

struct EmptyGithubPrs;
impl github_pull_requests_core::ports::GithubPullRequestListing for EmptyGithubPrs {
    async fn list_pull_requests(
        &self,
        _: Option<String>,
        _: Vec<foreign_entity_core::models::SourceId>,
        _: u32,
        _: foreign_entity_core::ports::ForeignEntityListQuery,
        _: item_filters::ast::LiteralTree<
            item_filters::ast::github_pull_request::GithubPullRequestLiteral,
        >,
        _: github_pull_requests_core::models::GithubPullRequestSortDirection,
    ) -> Result<
        Vec<foreign_entity_core::models::ForeignEntity>,
        github_pull_requests_core::models::GithubPullRequestError,
    > {
        Ok(Vec::new())
    }
}

type RealCrmSoupService = Arc<
    SoupImpl<
        EmptySoupRepo,
        EmptyFrecency,
        EmptyEmailPreview,
        EmptyChannels,
        EmptyCalls,
        CrmServiceImpl<InMemoryCompaniesRepo, NoOpMetadataResolver>,
        EmptyGithubPrs,
    >,
>;

type RealCrmSchema = SoupSchema<
    RealCrmSoupService,
    NoOpSoupRealtimeSubscriptionService,
    NoopWebSocketNotificationSubscriptionService,
    graphql_activity::NoOpActivitySubscriptionService,
    CountingEmailService,
    RoleTeamAccessService,
    FakeAuthorizationService,
    RoleTestState,
    NoOpEntityPropertyWriter,
    UnavailableEntityMutationService,
    graphql_favorite::NoOpFavoriteMutationService,
    NoOpChannelActivityMutationService,
    NoOpNotificationMutationService,
    NoOpSoupNotificationEdgeReader,
    RecordingPropertiesReader,
    RecordingEmailContentReader,
    graphql_favorite::NoOpEntityFavoriteEdgeReader,
    graphql_permission::NoOpEntityPermissionEdgeReader,
    RecordingActivityReader,
>;

fn test_company(index: usize, name: &str, hidden: bool) -> CrmCompanyForSoup {
    let id = Uuid::from_u128(0x8800 + index as u128);
    let ts = DateTime::from_timestamp(1_700_000_000 - (index as i64) * 60, 0).unwrap();
    CrmCompanyForSoup {
        company: CrmCompany {
            id,
            team_id: TEAM_ID,
            email_sync: true,
            hidden,
            created_at: ts,
            updated_at: ts,
            domains: vec![CrmDomain {
                id: Uuid::from_u128(0x9800 + index as u128),
                company_id: id,
                domain: format!("company-{index:02}.example"),
                created_at: ts,
            }],
        },
        name: Some(name.to_owned()),
        description: None,
        icon_url: None,
        custom_logo_file_id: None,
        viewed_at: None,
        private: false,
    }
}

fn graphql_id_or(ids: &[Uuid]) -> String {
    match ids {
        [only] => format!(r#"{{ literal: {{ id: "{only}" }} }}"#),
        many => {
            let (left, right) = many.split_at(many.len() / 2);
            format!(
                r#"{{ or: {{ left: {}, right: {} }} }}"#,
                graphql_id_or(left),
                graphql_id_or(right)
            )
        }
    }
}

fn company_only_filters(crm_company_filter: Option<&str>) -> String {
    let nil = Uuid::nil();
    let company_part = crm_company_filter
        .map(|expr| format!(", crmCompanyFilter: {expr}"))
        .unwrap_or_default();
    format!(
        r#"{{
            calendarEventFilter: {{ literal: {{ id: "{nil}" }} }},
            documentFilter: {{ literal: {{ id: "{nil}" }} }},
            projectFilter: {{ literal: {{ projectIdSelf: "{nil}" }} }},
            chatFilter: {{ literal: {{ chatId: "{nil}" }} }},
            emailFilter: {{ tree: {{ literal: {{ threadId: "{nil}" }} }} }},
            channelFilter: {{ literal: {{ channelId: "{nil}" }} }},
            channelThreadFilter: {{ literal: {{ threadId: "{nil}" }} }},
            callFilter: {{ literal: {{ callId: "{nil}" }} }},
            foreignEntityFilter: {{ literal: {{ id: "{nil}" }} }},
            agentSessionFilter: {{ literal: {{ id: "{nil}" }} }}
            {company_part}
        }}"#
    )
}

fn real_crm_soup(
    companies: Vec<CrmCompanyForSoup>,
    viewed: Vec<(&'static str, Uuid, DateTime<Utc>)>,
) -> RealCrmSoupService {
    real_crm_soup_with_private_owners(companies, viewed, HashMap::new())
}

fn real_crm_soup_with_private_owners(
    companies: Vec<CrmCompanyForSoup>,
    viewed: Vec<(&'static str, Uuid, DateTime<Utc>)>,
    private_owners: HashMap<Uuid, String>,
) -> RealCrmSoupService {
    Arc::new(SoupImpl::new(
        EmptySoupRepo,
        EmptyFrecency,
        EmptyEmailPreview,
        EmptyChannels,
        EmptyCalls,
        CrmServiceImpl::new(
            InMemoryCompaniesRepo {
                companies,
                private_owners,
                viewed,
            },
            NoOpMetadataResolver,
        ),
        EmptyGithubPrs,
    ))
}

struct RealCrmGraphHarness {
    schema: RealCrmSchema,
    state: RoleTestState,
    soup_service: RealCrmSoupService,
    email_service: CountingEmailService,
    properties_reader: RecordingPropertiesReader,
    activity_reader: RecordingActivityReader,
    pipelines: Arc<RecordingPipelines>,
}

impl RealCrmGraphHarness {
    fn new(companies: Vec<CrmCompanyForSoup>) -> Self {
        Self::new_with_private_owners(companies, HashMap::new())
    }

    fn new_with_private_owners(
        companies: Vec<CrmCompanyForSoup>,
        private_owners: HashMap<Uuid, String>,
    ) -> Self {
        let soup_service = real_crm_soup_with_private_owners(companies, Vec::new(), private_owners);
        let email_service = CountingEmailService::default();
        let entity_access = Arc::new(RoleTeamAccessService::new());
        let state = RoleTestState {
            authorization: MacroAuthorizationState::new(Arc::new(
                FakeAuthorizationService::default(),
            )),
            email: EmailRouterState::new(email_service.clone()),
            entity_access,
        };
        let schema: RealCrmSchema = build_schema_with_services(
            soup_service.clone(),
            NoOpSoupRealtimeSubscriptionService,
            NoopWebSocketNotificationSubscriptionService,
            graphql_activity::NoOpActivitySubscriptionService,
        );
        Self {
            schema,
            state,
            soup_service,
            email_service,
            properties_reader: RecordingPropertiesReader::default(),
            activity_reader: RecordingActivityReader::default(),
            pipelines: Arc::new(RecordingPipelines::default()),
        }
    }

    async fn execute_as(&self, user: &'static str, query: &str) -> async_graphql::Response {
        let user_id = MacroUserIdStr::parse_from_str(user).unwrap();
        let request = async_graphql::Request::new(query)
            .data(GraphqlRequestParts::new(internal_parts(user)))
            .data(self.state.clone())
            .data(self.state.email.service())
            .data(graphql_soup::PrimarySoupItemLoader::new(
                self.soup_service.clone(),
                Arc::new(self.email_service.clone()),
                self.state.entity_access.as_ref().clone(),
            ))
            .data(graphql_properties::entity_properties_loader(
                user_id.clone(),
                self.properties_reader.clone(),
            ))
            .data(self.activity_reader.clone())
            .data(graphql_activity::entity_activity_loader(
                user_id.clone(),
                self.activity_reader.clone(),
            ))
            .data(
                Arc::new(activity_core::property_visibility::NoActivityPropertyVisibility)
                    as Arc<dyn activity_core::property_visibility::ActivityPropertyVisibility>,
            )
            .data(graphql_crm::pipeline_entries_loader(
                graphql_crm::CrmGraphqlContext::new(self.pipelines.clone()),
                user_id,
            ));
        self.schema.execute(request).await
    }
}

#[tokio::test]
async fn graphql_soup_entity_resolves_archived_company_for_admins_and_hides_it_from_members() {
    let active = test_company(1, "Acme Active", false);
    let archived = test_company(2, "Zulu Archived", true);
    let active_id = active.company.id;
    let archived_id = archived.company.id;
    let harness = RealCrmGraphHarness::new(vec![active, archived]);

    let query_for = |id: Uuid| {
        format!(
            r#"{{ user {{ soupEntity(input: {{ entityType: CRM_COMPANY, entityId: "{id}" }}) {{
                __typename
                ... on GraphqlSoupCrmCompany {{
                    id
                    hidden
                    properties {{ id }}
                    pipelineEntries {{ id }}
                    activity {{ occurredAt }}
                }}
            }} }} }}"#
        )
    };

    // Team owner and admin resolve the archived company through PrimarySoupItemLoader
    // and trigger its Properties, Pipelines, and Activity edge loaders.
    for user in [OWNER_USER, ADMIN_USER] {
        harness.properties_reader.asked.lock().unwrap().clear();
        harness.pipelines.asked.lock().unwrap().clear();
        harness.activity_reader.edge_calls.lock().unwrap().clear();

        let response = harness.execute_as(user, &query_for(archived_id)).await;
        assert!(response.errors.is_empty(), "{user}: {:?}", response.errors);
        let entity = &response.data.into_json().unwrap()["user"]["soupEntity"];
        assert_eq!(entity["__typename"], "GraphqlSoupCrmCompany");
        assert_eq!(entity["id"], archived_id.to_string());
        assert_eq!(entity["hidden"], true);
        assert_eq!(
            *harness.properties_reader.asked.lock().unwrap(),
            vec![KindEntityType::CrmCompany.with_entity_string(archived_id.to_string())],
            "{user} should load properties edge for archived company"
        );
        assert_eq!(
            *harness.pipelines.asked.lock().unwrap(),
            vec![(PipelineRecordType::Company, vec![archived_id])],
            "{user} should load pipelineEntries edge for archived company"
        );
        let activity_ids: Vec<String> = harness
            .activity_reader
            .edge_calls
            .lock()
            .unwrap()
            .iter()
            .flatten()
            .map(|k| k.entity.entity_id.to_string())
            .collect();
        assert_eq!(
            activity_ids,
            vec![archived_id.to_string()],
            "{user} should load activity edge for archived company"
        );
    }

    // Plain team member gets null for the archived company and never invokes its edge loaders.
    harness.properties_reader.asked.lock().unwrap().clear();
    harness.pipelines.asked.lock().unwrap().clear();
    harness.activity_reader.edge_calls.lock().unwrap().clear();
    let member_archived = harness
        .execute_as(MEMBER_USER, &query_for(archived_id))
        .await;
    assert!(
        member_archived.errors.is_empty(),
        "{:?}",
        member_archived.errors
    );
    assert!(
        member_archived.data.into_json().unwrap()["user"]["soupEntity"].is_null(),
        "plain member must not resolve archived company through soupEntity"
    );
    assert!(harness.properties_reader.asked.lock().unwrap().is_empty());
    assert!(harness.pipelines.asked.lock().unwrap().is_empty());
    assert!(
        harness
            .activity_reader
            .edge_calls
            .lock()
            .unwrap()
            .is_empty()
    );

    // Plain team member still resolves an active company normally.
    let member_active = harness.execute_as(MEMBER_USER, &query_for(active_id)).await;
    assert!(
        member_active.errors.is_empty(),
        "{:?}",
        member_active.errors
    );
    let active_entity = &member_active.data.into_json().unwrap()["user"]["soupEntity"];
    assert_eq!(active_entity["__typename"], "GraphqlSoupCrmCompany");
    assert_eq!(active_entity["id"], active_id.to_string());
    assert_eq!(active_entity["hidden"], false);
}

#[tokio::test]
async fn graphql_soup_exact_id_lists_preserve_archived_companies_across_pages_and_name_sort_for_admins_only()
 {
    // 25 companies: 1..=24 active, #25 ("Zulu Archived") archived and sorting last
    // under both UPDATED_AT DESC and NAME ASC so it lands on page 2 with limit = 20.
    let mut companies: Vec<CrmCompanyForSoup> = (1..=24)
        .map(|i| test_company(i, &format!("Company {i:02}"), false))
        .collect();
    let archived = test_company(25, "Zulu Archived", true);
    let archived_id = archived.company.id;
    companies.push(archived);
    let all_ids: Vec<Uuid> = companies.iter().map(|c| c.company.id).collect();
    let harness = RealCrmGraphHarness::new(companies);

    let exact_id_expr = graphql_id_or(&all_ids);
    let exact_filters = company_only_filters(Some(&exact_id_expr));
    let single_archived_filters = company_only_filters(Some(&graphql_id_or(&[archived_id])));
    let browse_filters = company_only_filters(None);

    let extract_page = |response: async_graphql::Response| -> (Vec<String>, Option<String>) {
        assert!(response.errors.is_empty(), "{:?}", response.errors);
        let data = response.data.into_json().unwrap();
        let soup = &data["user"]["soup"];
        let ids = soup["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["id"].as_str().unwrap().to_owned())
            .collect();
        let next = soup["nextCursor"].as_str().map(str::to_owned);
        (ids, next)
    };

    // 1. Paginated timestamp-sorted exact-ID list (limit = 20):
    //    admin gets the archived 25th company on page 2; plain member gets only the 24 active ones.
    let updated_page1_query = format!(
        r#"{{ user {{ soup(input: {{ initial: {{ limit: 20, sortMethod: UPDATED_AT, filters: {exact_filters} }} }}) {{
            items {{ ... on GraphqlSoupCrmCompany {{ id hidden }} }}
            nextCursor
        }} }} }}"#
    );
    let (admin_p1, admin_cursor) =
        extract_page(harness.execute_as(ADMIN_USER, &updated_page1_query).await);
    assert_eq!(admin_p1.len(), 20);
    assert!(!admin_p1.contains(&archived_id.to_string()));
    let admin_cursor = admin_cursor.expect("admin page 1 emits cursor");
    let (admin_p2, _) = extract_page(
        harness
            .execute_as(
                ADMIN_USER,
                &format!(
                    r#"{{ user {{ soup(input: {{ continuation: {{ cursor: "{admin_cursor}" }} }}) {{
                        items {{ ... on GraphqlSoupCrmCompany {{ id hidden }} }}
                        nextCursor
                    }} }} }}"#
                ),
            )
            .await,
    );
    assert_eq!(admin_p2.len(), 5);
    assert!(
        admin_p2.contains(&archived_id.to_string()),
        "admin timestamp continuation must include archived company on page 2"
    );

    let (member_p1, member_cursor) =
        extract_page(harness.execute_as(MEMBER_USER, &updated_page1_query).await);
    assert_eq!(member_p1.len(), 20);
    let member_cursor = member_cursor.expect("member page 1 emits cursor");
    let (member_p2, _) = extract_page(
        harness
            .execute_as(
                MEMBER_USER,
                &format!(
                    r#"{{ user {{ soup(input: {{ continuation: {{ cursor: "{member_cursor}" }} }}) {{
                        items {{ ... on GraphqlSoupCrmCompany {{ id hidden }} }}
                        nextCursor
                    }} }} }}"#
                ),
            )
            .await,
    );
    assert_eq!(member_p2.len(), 4);
    assert!(
        !member_p2.contains(&archived_id.to_string()),
        "plain member timestamp continuation must stay active-only"
    );

    // 2. Name-sorted exact-ID list (single archived ID on page 1 AND 25-ID list across pages 1..2):
    let single_name_query = format!(
        r#"{{ user {{ soup(input: {{ initial: {{ limit: 20, sortMethod: NAME, sortDirection: ASC, filters: {single_archived_filters} }} }}) {{
            items {{ ... on GraphqlSoupCrmCompany {{ id hidden }} }}
            nextCursor
        }} }} }}"#
    );
    let (admin_single_name, _) =
        extract_page(harness.execute_as(ADMIN_USER, &single_name_query).await);
    assert_eq!(admin_single_name, vec![archived_id.to_string()]);
    let (member_single_name, _) =
        extract_page(harness.execute_as(MEMBER_USER, &single_name_query).await);
    assert!(member_single_name.is_empty());

    let name_page1_query = format!(
        r#"{{ user {{ soup(input: {{ initial: {{ limit: 20, sortMethod: NAME, sortDirection: ASC, filters: {exact_filters} }} }}) {{
            items {{ ... on GraphqlSoupCrmCompany {{ id hidden }} }}
            nextCursor
        }} }} }}"#
    );
    let (admin_name_p1, admin_name_cursor) =
        extract_page(harness.execute_as(ADMIN_USER, &name_page1_query).await);
    assert_eq!(admin_name_p1.len(), 20);
    let admin_name_cursor = admin_name_cursor.expect("admin name page 1 emits cursor");
    let (admin_name_p2, _) = extract_page(
        harness
            .execute_as(
                ADMIN_USER,
                &format!(
                    r#"{{ user {{ soup(input: {{ continuation: {{ cursor: "{admin_name_cursor}", sortDirection: ASC }} }}) {{
                        items {{ ... on GraphqlSoupCrmCompany {{ id hidden }} }}
                        nextCursor
                    }} }} }}"#
                ),
            )
            .await,
    );
    assert_eq!(admin_name_p2.len(), 5);
    assert!(
        admin_name_p2.contains(&archived_id.to_string()),
        "admin Name-sorted continuation must include archived company on page 2"
    );

    let (member_name_p1, member_name_cursor) =
        extract_page(harness.execute_as(MEMBER_USER, &name_page1_query).await);
    assert_eq!(member_name_p1.len(), 20);
    let member_name_cursor = member_name_cursor.expect("member name page 1 emits cursor");
    let (member_name_p2, _) = extract_page(
        harness
            .execute_as(
                MEMBER_USER,
                &format!(
                    r#"{{ user {{ soup(input: {{ continuation: {{ cursor: "{member_name_cursor}", sortDirection: ASC }} }}) {{
                        items {{ ... on GraphqlSoupCrmCompany {{ id hidden }} }}
                        nextCursor
                    }} }} }}"#
                ),
            )
            .await,
    );
    assert_eq!(member_name_p2.len(), 4);
    assert!(
        !member_name_p2.contains(&archived_id.to_string()),
        "plain member Name-sorted continuation must stay active-only"
    );

    // 3. Browse lists (no explicit company IDs) keep archived companies excluded for everyone.
    for sort_clause in [
        "sortMethod: UPDATED_AT",
        "sortMethod: NAME, sortDirection: ASC",
    ] {
        let browse_query = format!(
            r#"{{ user {{ soup(input: {{ initial: {{ limit: 50, {sort_clause}, filters: {browse_filters} }} }}) {{
                items {{ ... on GraphqlSoupCrmCompany {{ id hidden }} }}
                nextCursor
            }} }} }}"#
        );
        for user in [ADMIN_USER, MEMBER_USER] {
            let (ids, _) = extract_page(harness.execute_as(user, &browse_query).await);
            assert_eq!(
                ids.len(),
                24,
                "{user} {sort_clause} browse stays active-only"
            );
            assert!(!ids.contains(&archived_id.to_string()));
        }
    }
}

#[tokio::test]
async fn graphql_soup_entity_and_soup_lists_enforce_private_company_ownership_even_against_admins()
{
    let shared = test_company(1, "Shared Co", false);
    let shared_id = shared.company.id;
    let member_private = test_company(2, "Member Private Co", false);
    let private_id = member_private.company.id;

    let harness = RealCrmGraphHarness::new_with_private_owners(
        vec![shared, member_private],
        HashMap::from([(private_id, MEMBER_USER.to_string())]),
    );
    let entity_query = format!(
        r#"{{ user {{ soupEntity(input: {{ entityType: CRM_COMPANY, entityId: "{private_id}" }}) {{
            __typename
            ... on GraphqlSoupCrmCompany {{ id displayName }}
        }} }} }}"#
    );
    let browse_filters = company_only_filters(None);
    let exact_filters = company_only_filters(Some(&graphql_id_or(&[shared_id, private_id])));
    let browse_query = format!(
        r#"{{ user {{ soup(input: {{ initial: {{ limit: 50, sortMethod: UPDATED_AT, filters: {browse_filters} }} }}) {{
            items {{ ... on GraphqlSoupCrmCompany {{ id }} }}
        }} }} }}"#
    );
    let exact_query = format!(
        r#"{{ user {{ soup(input: {{ initial: {{ limit: 50, sortMethod: UPDATED_AT, filters: {exact_filters} }} }}) {{
            items {{ ... on GraphqlSoupCrmCompany {{ id }} }}
        }} }} }}"#
    );

    // The owning plain member resolves their private company via soupEntity, browse, and exact IDs.
    let owner_entity = harness.execute_as(MEMBER_USER, &entity_query).await;
    assert!(owner_entity.errors.is_empty(), "{:?}", owner_entity.errors);
    assert_eq!(
        owner_entity.data.into_json().unwrap()["user"]["soupEntity"]["id"],
        private_id.to_string()
    );
    for query in [&browse_query, &exact_query] {
        let resp = harness.execute_as(MEMBER_USER, query).await;
        assert!(resp.errors.is_empty(), "{:?}", resp.errors);
        let ids: Vec<String> = resp.data.into_json().unwrap()["user"]["soup"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["id"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(ids.len(), 2);
        assert!(ids.contains(&private_id.to_string()));
        assert!(ids.contains(&shared_id.to_string()));
    }

    // Team admins and team owners cannot resolve another member's private company.
    for role_user in [ADMIN_USER, OWNER_USER] {
        let entity_resp = harness.execute_as(role_user, &entity_query).await;
        assert!(entity_resp.errors.is_empty(), "{:?}", entity_resp.errors);
        assert!(
            entity_resp.data.into_json().unwrap()["user"]["soupEntity"].is_null(),
            "{role_user} must not resolve another member's private company via soupEntity"
        );
        for query in [&browse_query, &exact_query] {
            let resp = harness.execute_as(role_user, query).await;
            assert!(resp.errors.is_empty(), "{:?}", resp.errors);
            let ids: Vec<String> = resp.data.into_json().unwrap()["user"]["soup"]["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|i| i["id"].as_str().unwrap().to_owned())
                .collect();
            assert_eq!(ids, vec![shared_id.to_string()], "{role_user}");
        }
    }
}
