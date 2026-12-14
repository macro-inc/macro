use contacts_core::list_writes::ListWritesGate;
use contacts_core::service::SqsContactsIngress;
use contacts_outbound::ingress::SqsContactsQueue;
use email_thread_summary_core::{ThreadSummaryError, ThreadSummaryReader};
use email_thread_summary_outbound::PgThreadSummaries;
use feature_flags_outbound::FeatureFlagsClient;

use crate::{config::Config, service::s3::S3};
use axum::extract::FromRef;
use channels_inbound::{axum_router::ChannelsRouterState, list_router::ChannelListRouterState};
use channels_outbound::{
    connection_gateway_realtime::ConnectionGatewayChannelRealtimePublisher,
    contacts_dispatcher::ContactsChannelDispatcher,
    notification_sender::{NotificationChannelSender, NotificationReaderCompletion},
    pg_channel_reference_share_permissions::PgChannelReferenceSharePermissions,
    pg_channels_repo::PgChannelsRepo,
    pg_side_effect_context::PgChannelSideEffectContext,
};
use connection_gateway_client::client::ConnectionGatewayClient;
use documents_core::purge::DocumentPurger;
use documents_core::service::DocumentServiceImpl;
use documents_inbound::axum_router::DocumentRouterState;
use documents_outbound::pg_document_repo::PgDocumentRepo;
use documents_outbound::s3_upload_url::S3UploadUrlAdapter;
use dynamodb_client::DynamodbClient;
use entity_access_outbound::PgAccessRepository;
use {
    account_manager_core::service::AccountManagerServiceImpl,
    account_manager_inbound::axum_router::AccountManagerRouterState,
    account_manager_outbound::dm_delivery::DmAccountManagerDelivery,
    account_manager_outbound::notices::IngressAccountManagerNotifier,
    account_manager_outbound::pg_account_manager_repo::PgAccountManagerRepo,
};
use {
    bots_core::service::BotServiceImpl, bots_inbound::axum_router::BotsRouterState,
    bots_inbound::channel_webhook_router::ChannelBotWebhookRouterState,
    bots_outbound::pg_bots_repo::PgBotsRepo,
};
use {
    calcom_webhooks_core::service::CalWebhookServiceImpl,
    calcom_webhooks_inbound::cal_webhook_router::CalWebhookRouterState,
    calcom_webhooks_outbound::analytics_client::AnalyticsClientSink,
};
use {
    calendar_events_core::ports::CalendarEventLabelReader,
    calendar_events_core::service::CalendarService,
    calendar_events_inbound::axum_router::CalendarRouterState,
    calendar_events_outbound::pg::PgCalendarRepository,
};
use {
    call_core::service::CallServiceImpl, call_inbound::axum_router::CallRouterState,
    call_inbound::axum_router::InternalCallRouterState,
    call_inbound::axum_router::WebhookRouterState,
    call_outbound::livekit_rtc_client::LivekitRtcClient, call_outbound::pg_call_repo::PgCallRepo,
};
use {
    channel_labels_core::service::ChannelLabelsServiceImpl,
    channel_labels_inbound::axum_router::ChannelLabelsRouterState,
    channel_labels_outbound::pg_channel_labels_repo::PgChannelLabelsRepo,
};
use {
    channels_core::list_service::ChannelListServiceImpl,
    channels_core::service::ChannelServiceImpl,
    channels_core::side_effects::ChannelSideEffectService,
    channels_core::side_effects::SpawnedChannelEventDispatcher,
};
use {
    connection_core::service::ConnectionServiceImpl,
    connection_outbound::connection_gateway_client::ConnectionGatewayImpl,
};
use {
    documents_core::ports::TaskPropertiesPort, documents_core::ports::credited_task_edit_receipt,
    documents_core::ports::task_property_edit_receipt,
};
use {
    documents_outbound::document_purge::LegacyDocumentPurgeRepository,
    documents_outbound::document_purge::RedisDocxPartReferences,
    documents_outbound::document_purge::SqsDocumentPurgeQueue,
};
use {
    email_core::ports::ReadonlyEmailPreviewAdapter, email_core::service::EmailServiceImpl,
    email_outbound::EmailPgRepo,
};
use {
    entity_access_core::models::EditAccessLevel, entity_access_core::models::EntityAccessAuth,
    entity_access_core::models::EntityAccessReceipt, entity_access_core::models::ViewAccessLevel,
    entity_access_core::service::EntityAccessServiceImpl,
};
use {
    favorites_core::mutation_service::FavoritesMutationServiceImpl,
    favorites_core::service::FavoritesServiceImpl,
    favorites_inbound::axum_router::FavoritesRouterState,
    favorites_outbound::pg_favorites_repo::PgFavoritesRepo,
};
use {
    macro_event_broker_core::MacroEventBrokerService,
    macro_event_broker_outbound::kafka_event_publisher::KafkaEventPublisher,
};
use {
    user_api_key_core::service::UserApiKeyServiceImpl,
    user_api_key_inbound::axum_router::UserApiKeyRouterState,
    user_api_key_outbound::pg_user_api_keys_repo::PgUserApiKeysRepo,
};

use channels_core::channel_names::ChannelNames;
use channels_outbound::channel_name::PgChannelNames;
use collab_surface_inbound::axum_router::CollabSurfaceRouterState;
use databases_inbound::axum_router::DatabasesRouterState;
use databases_outbound::gateway_event_publisher::GatewayTableEventPublisher;
use databases_outbound::wiring::PgDatabasesService;
use entity_registry_core::OwnerGrantPolicy;
use entity_registry_db_utils::OwnedEntityRegistrar;
use folder_core::service::ProjectServiceImpl;
use folder_inbound::axum_router::ProjectRouterState;
use folder_outbound::DynamoBulkUploadAdapter;
use folder_outbound::PgProjectRepo;
use folder_outbound::S3ProjectUploadAdapter;
use folder_outbound::ShaCountAdapter;
use folder_outbound::SqsProjectSearchIndexer;
use foreign_entity_core::service::ForeignEntityServiceImpl;
use foreign_entity_inbound::axum_router::ForeignEntityRouterState;
use foreign_entity_outbound::pg_foreign_entity_repo::PgForeignEntityRepo;
use frecency_core::services::FrecencyQueryServiceImpl;
use frecency_outbound::postgres::FrecencyPgStorage;
use github_core::service::GithubSyncServiceImpl;
use github_core::service::PullRequestIndexService;
use github_inbound::pull_request_index_router::PullRequestIndexRouterState;
use github_outbound::connection_gateway_realtime::ConnectionGatewayGithubRealtime;
use github_outbound::github_sync_client::GithubSyncClientImpl;
use github_outbound::pg_github_sync_repo::PgGithubSyncRepo;
use github_outbound::pull_request_diff::GithubPullRequestDiffClient;
use github_outbound::pull_request_images::GithubPullRequestImageClient;
use github_pull_requests_core::service::GithubPullRequestChangesServiceImpl;
use github_pull_requests_core::service::GithubPullRequestChangesetStore;
use github_pull_requests_core::service::GithubPullRequestImagesServiceImpl;
use github_pull_requests_core::service::GithubPullRequestServiceImpl;
use github_pull_requests_inbound::axum_router::GithubPullRequestRouterState;
use github_pull_requests_inbound::changes_router::GithubPullRequestChangesRouterState;
use github_pull_requests_inbound::images_router::GithubPullRequestImagesRouterState;
use github_pull_requests_outbound::pg_github_pull_request_repo::PgGithubPullRequestRepo;
use github_pull_requests_outbound::s3_patch_store::S3GithubPullRequestPatchStore;
use macro_auth::middleware::decode_jwt::JwtValidationArgs;
use macro_authorization_core::service::MacroAuthorizationServiceImpl;
use macro_authorization_inbound::MacroAuthorizationState;
use macro_authorization_outbound::MacroAuthJwtValidator;
use macro_env_var::env_var;
use macro_sha_count_client::Redis;
use notification_core::service::SqsNotificationIngress;
use notification_outbound::queue::SqsQueue;
use opensearch_client::OpensearchClient;
use project_core::service::InitiativeServiceImpl;
use project_inbound::axum_router::InitiativeRouterState;
use project_outbound::PgInitiativeRepo;
use properties_core::PropertiesServiceImpl;
use properties_inbound::axum_router::PropertiesRouterState;
use properties_outbound::notification_service::NotificationServiceImpl;
use properties_outbound::permission_service::PermissionServiceImpl;
use properties_outbound::properties_pg_repo::PropertiesPgRepo;
use properties_types::service::property_change_source::PropertyChangeSource;
use properties_types::service::property_value::PropertyValue;
use readonly_pool::ReadOnlyPool;
use reminders_inbound::axum_router::RemindersRouterState;
use reminders_outbound::pg_reminders_repo::PgRemindersRepo;
use search_service_inbound::api::context::SearchHandlerState;
use search_service_outbound::adapters::PgSearchAdapters;
use soup_core::service::SoupImpl;
use soup_inbound::axum_router::SoupRouterState;
use soup_outbound::pg_soup_repo::PgSoupRepo;
use soup_realtime_core::service::SoupRealtimeConsumerService;
use soup_realtime_inbound::soup_consumer::SoupTopicConsumer;
use sqlx::PgPool;
use std::sync::Arc;
use sync_service_client::SyncServiceClient;
use system_properties_core::model::SystemPropertyKey;
use system_properties_core::service::SystemPropertiesService as _;
use system_properties_core::service::SystemPropertiesServiceImpl;
use system_properties_outbound::pgpool::PgSystemPropertiesRepository;
use webhook_core::service::WebhookServiceImpl;
use webhook_inbound::axum_router::WebhookRouterState as MacroWebhookRouterState;
use webhook_outbound::http_validator::ReqwestWebhookValidationClient;
use webhook_outbound::pg_repository::PgRepository as PgWebhookRepo;
use {
    agent_session_core::search::AgentSessionSearchMetadataService,
    agent_session_core::search::AgentSessionSearchMetadataServiceImpl,
    agent_session_outbound::postgres::PgAgentSessionRepo,
};

/// Event broker shared by DSS services.
pub(crate) type DssEventBroker = MacroEventBrokerService<
    KafkaEventPublisher,
    macro_event_broker_outbound::spawner::TrackedSpawner,
>;

/// The notification service behind the GraphQL mutations that change a
/// notification's state. Unlike [`agent_tools::ToolNotificationService`], it
/// publishes each change, so the viewer's other sessions and the server's
/// own live feeds and unread counts hear a read or a done made here.
pub(crate) type GraphqlNotificationWriter = notification_core::service::NotificationReaderService<
    notification_outbound::repository::DbNotificationRepository<sqlx::PgPool>,
    agent_tools::ToolNotificationQueue,
    agent_tools::NoOpSnsEndpointManager,
    notification_outbound::kafka_notification_realtime::KafkaNotificationRealtimePublisher<
        DssEventBroker,
    >,
>;

/// CRM service for DSS — no-op resolver since DSS doesn't populate.
pub(crate) type DssCrmService = crm_core::service::CrmServiceImpl<
    crm_outbound::companies_repo::CompaniesRepositoryImpl,
    crm_outbound::no_op_resolver::NoOpCompanyMetadataResolver,
>;

pub(crate) type DssEmailService = EmailServiceImpl<
    EmailPgRepo,
    FrecencyQueryServiceImpl<FrecencyPgStorage>,
    email_outbound::sqs_enqueuer::SqsEmailEnqueuer,
    DssCrmService,
    EntityAccessManagementService,
    DssEventBroker,
>;

/// CRM router state.
pub(crate) type DssCrmStageService =
    crm_core::stages::CrmStageServiceImpl<crm_outbound::companies_repo::CompaniesRepositoryImpl>;

pub(crate) type DssPipelineService = crm_core::pipelines::PipelineServiceImpl<
    crm_outbound::pipelines::PgPipelineRepo<
        databases_outbound::pg_cell_store::PgCellStore<PropertiesPgRepo>,
    >,
    DatabasesServiceType,
    EntityAccessService,
    crm_outbound::companies_repo::CompaniesRepositoryImpl,
>;
pub(crate) type DssPipelineState = crm_inbound::pipelines::PipelineRouterState<
    DssPipelineService,
    EntityAccessService,
    AuthorizationService,
>;

pub(crate) type DssPipelineWorkflowState =
    crm_inbound::pipeline_workflows::PipelineWorkflowRouterState<
        agent_tools::ToolPipelineWorkflows,
        agent_tools::ToolCrmTransferService,
        AuthorizationService,
    >;

/// Merging duplicate CRM records, across every owner of rows that name them.
pub(crate) type DssMergeService = crm_core::record_merge::service::RecordMergeService<
    crm_outbound::record_merge::PgRecordMergeRepository<DatabasesServiceType>,
>;
pub(crate) type DssMergeState = crm_inbound::record_merge::MergeRouterState<
    DssMergeService,
    EntityAccessService,
    AuthorizationService,
>;

pub(crate) type DssRemovalService = crm_core::mailbox_removal::service::MailboxRemovalService<
    crm_outbound::companies_repo::CompaniesRepositoryImpl,
>;
pub(crate) type DssRemovalState = crm_inbound::mailbox_removal::RemovalRouterState<
    DssRemovalService,
    EntityAccessService,
    AuthorizationService,
>;

pub(crate) type DssCrmState = crm_inbound::axum_router::CrmRouterState<
    DssCrmService,
    DssCrmStageService,
    EntityAccessService,
    AuthorizationService,
>;

pub(crate) type DssSoupService = SoupImpl<
    PgSoupRepo,
    FrecencyQueryServiceImpl<FrecencyPgStorage>,
    crate::service::email_previews::ConsistentEmailPreviewReader<
        ReadonlyEmailPreviewAdapter<DssEmailService>,
        ReadonlyEmailPreviewAdapter<DssEmailService>,
    >,
    ChannelListServiceImpl<PgChannelsRepo, PgChannelsRepo, FrecencyPgStorage>,
    call_core::service::CallRecordQueryServiceImpl<call_outbound::pg_call_repo::PgCallRepo>,
    DssCrmService,
    GithubPullRequestServiceType,
>;

type DssSoupState =
    SoupRouterState<DssSoupService, DssEmailService, EntityAccessService, AuthorizationService>;

/// Realtime Soup consumer service used by GraphQL subscriptions.
pub(crate) type DssSoupRealtimeService = SoupRealtimeConsumerService<SoupTopicConsumer>;

/// Realtime notification consumer service used by GraphQL subscriptions.
pub(crate) type DssNotificationRealtimeService =
    notification_core::service::WebSocketNotificationConsumerService<
        notification_inbound::notification_consumer::NotificationTopicConsumer<
            model_notifications::NotifEvent,
        >,
        model_notifications::NotifEvent,
    >;

/// Realtime activity consumer service used by GraphQL subscriptions.
pub(crate) type DssActivityRealtimeService = activity_core::ActivityRealtimeConsumerService<
    activity_inbound::activity_topic_consumer::ActivityTopicConsumer,
>;

/// GraphQL Soup schema wired to the DSS services; the `ApiContext` state
/// parameter lets GraphQL resolvers run the same axum extractors as the REST
/// routes, lazily, against the stored request parts.
pub(crate) type DssGraphqlSoupSchema = complete_graph::SharedSoupSchema<
    DssSoupService,
    DssSoupRealtimeService,
    DssNotificationRealtimeService,
    DssActivityRealtimeService,
    DssEmailService,
    EntityAccessService,
    AuthorizationService,
    ApiContext,
    complete_graph::PropertiesEntityPropertyWriter<PropertiesService, EntityAccessService>,
    DssEntityMutationService,
    FavoritesMutationServiceType,
    DssChannelService,
    GraphqlNotificationWriter,
    Arc<agent_tools::ToolNotificationService>,
    complete_graph::PropertiesEntityPropertyReader<PropertiesService, EntityAccessService>,
    complete_graph::EmailServiceEmailContentReader<DssEmailService, EntityAccessService>,
    Arc<FavoritesServiceType>,
    Arc<EntityAccessService>,
    DssActivityReader,
>;

/// GraphQL activity reader over the Postgres activity log (readonly pool).
pub(crate) type DssActivityReader = complete_graph::ActivityPortReader<
    activity_core::visible_reads::VisibleActivityReads<
        activity_outbound::pg_activity_repo::PgActivityRepo,
        activity_outbound::entity_access_audience::EntityAccessActivityAudience<
            EntityAccessService,
        >,
    >,
>;

type SystemPropertiesService = SystemPropertiesServiceImpl<PgSystemPropertiesRepository>;
pub(crate) type NotificationIngressType = SqsNotificationIngress<SqsQueue>;
pub(crate) type PropertiesService = PropertiesServiceImpl<
    PropertiesPgRepo,
    PermissionServiceImpl<EntityAccessService>,
    NotificationServiceImpl<NotificationIngressType>,
    DssEventBroker,
>;

/// Concrete properties router state wired into DSS.
pub(crate) type PropertiesHandlerState =
    PropertiesRouterState<PropertiesService, EntityAccessService, AuthorizationService>;

/// Standalone task settings router with its own properties-domain service.
pub(crate) type TaskSettingsHandlerState =
    properties_inbound::task_settings::TaskSettingsRouterState<
        properties_outbound::task_settings::PgTaskSettingsRepository,
        AuthorizationService,
    >;

/// Standalone status catalog router with its own properties-domain service.
pub(crate) type StatusOptionsHandlerState =
    properties_inbound::status_options::StatusOptionsRouterState<
        properties_outbound::status_options::PgStatusOptionsRepository,
        feature_flags_outbound::FeatureFlagsClient,
        AuthorizationService,
    >;

/// Type alias for the entity access service.
pub(crate) type EntityAccessService = EntityAccessServiceImpl<PgAccessRepository>;

/// Calendar occurrence query service.
pub(crate) type DssCalendarService = CalendarService<PgCalendarRepository>;

/// Calendar occurrence router state.
pub(crate) type DssCalendarState = CalendarRouterState<DssCalendarService, AuthorizationService>;

/// Service for asking to join calendar events shared with a channel.
pub(crate) type DssCalendarJoinRequestService =
    calendar_events_core::join_requests::CalendarJoinRequestServiceImpl<
        PgCalendarRepository,
        calendar_events_outbound::notification_notifier::NotificationCalendarJoinRequestNotifier<
            NotificationIngressType,
        >,
        calendar_events_outbound::gateway_refresh::GatewayCalendarRefresh,
    >;

/// Calendar join-request router state.
pub(crate) type DssCalendarJoinRequestState =
    calendar_events_inbound::join_request_router::CalendarJoinRequestRouterState<
        DssCalendarJoinRequestService,
        AuthorizationService,
    >;

/// Adapter implementing [`TaskPropertiesPort`] for the system properties service.
pub(crate) struct TaskPropertiesAdapter {
    pub system_properties: Arc<SystemPropertiesService>,
    pub properties: Arc<PropertiesService>,
    pub entity_access_service: Arc<EntityAccessService>,
}

impl TaskPropertiesPort for TaskPropertiesAdapter {
    async fn attach_task_properties(&self, entity_ids: Vec<String>) -> anyhow::Result<()> {
        self.system_properties
            .attach_task_properties(entity_ids)
            .await
            .map_err(Into::into)
    }

    #[tracing::instrument(
        skip_all,
        fields(
            task_id = %access.entity().entity_id,
            status,
            unchanged = tracing::field::Empty,
            credited = tracing::field::Empty
        ),
        err
    )]
    async fn update_task_status(
        &self,
        access: &EntityAccessReceipt<EditAccessLevel>,
        credited_user: Option<&macro_user_id::user_id::MacroUserIdStr<'static>>,
        source: Option<&PropertyChangeSource>,
        status: &str,
    ) -> anyhow::Result<()> {
        use properties_core::PropertiesService as _;

        let option_id = self
            .properties
            .catalog_status_option_by_name(access, source, status)
            .await?;
        let current = self
            .properties
            .get_system_property_value(
                &access.clone().try_into_requirement::<ViewAccessLevel>()?,
                SystemPropertyKey::Status,
            )
            .await?;
        // PR edits and comments re-send In Review; an unchanged status publishes nothing.
        if current == Some(PropertyValue::SelectOption(vec![option_id])) {
            tracing::Span::current().record("unchanged", true);
            return Ok(());
        }
        let access =
            credited_task_edit_receipt(self.entity_access_service.as_ref(), access, credited_user)
                .await;
        tracing::Span::current().record(
            "credited",
            matches!(access.auth(), EntityAccessAuth::Authenticated(_)),
        );
        self.properties
            .set_entity_property_with_source(
                &access,
                SystemPropertyKey::STATUS_UUID,
                Some(properties_types::api::requests::SetPropertyValue::SelectOption { option_id }),
                source.cloned(),
            )
            .await
            .map(|_| ())
            .map_err(Into::into)
    }

    async fn set_entity_property(
        &self,
        principal: &model_owner::CreationPrincipal,
        entity_id: &str,
        property_definition_id: uuid::Uuid,
        value: Option<properties_types::api::requests::SetPropertyValue>,
    ) -> anyhow::Result<()> {
        use properties_core::PropertiesService as _;

        let entity_access_receipt =
            task_property_edit_receipt(self.entity_access_service.as_ref(), principal, entity_id)
                .await?;
        self.properties
            .set_entity_property(&entity_access_receipt, property_definition_id, value)
            .await
            .map(|_| ())
            .map_err(Into::into)
    }

    async fn check_new_task_assignees(
        &self,
        principal: &model_owner::CreationPrincipal,
        value: &properties_types::api::requests::SetPropertyValue,
    ) -> Result<(), documents_core::models::DocumentError> {
        use documents_core::models::DocumentError;
        use properties_core::PropertiesService as _;

        match self
            .properties
            .check_new_entity_assignees(principal.user(), properties_types::EntityType::Task, value)
            .await
        {
            Ok(()) => Ok(()),
            Err(properties_core::PropertiesErr::Validation(reason)) => {
                Err(DocumentError::BadRequest(reason))
            }
            Err(error) => Err(DocumentError::Internal(error.into())),
        }
    }

    async fn attach_entity_property(
        &self,
        principal: &model_owner::CreationPrincipal,
        entity_id: &str,
        property_definition_id: uuid::Uuid,
    ) -> anyhow::Result<()> {
        use properties_core::PropertiesService as _;

        let entity_access_receipt =
            task_property_edit_receipt(self.entity_access_service.as_ref(), principal, entity_id)
                .await?;
        self.properties
            .attach_entity_property(&entity_access_receipt, property_definition_id)
            .await
            .map_err(Into::into)
    }

    async fn copy_task_properties(
        &self,
        from_task_id: &str,
        to_task_id: &str,
    ) -> anyhow::Result<()> {
        use system_properties_core::service::SystemPropertiesService as _;

        self.system_properties
            .copy_task_properties(from_task_id, to_task_id)
            .await
            .map_err(Into::into)
    }
}

pub(crate) type EntityAccessManagementService =
    entity_access_management_core::service::EntityAccessManagementServiceImpl<
        entity_access_management_outbound::PgRepository,
    >;

pub(crate) type DocumentService = DocumentServiceImpl<
    PgDocumentRepo<PgBotsRepo>,
    S3UploadUrlAdapter,
    TaskPropertiesAdapter,
    ConnectionServiceImpl<EntityAccessService, ConnectionGatewayImpl>,
    EntityAccessManagementService,
    ForeignEntityServiceImpl<PgForeignEntityRepo>,
    DssEventBroker,
    documents_outbound::clients::SyncServiceDocuments,
>;

/// Permanent document purge wired into DSS.
pub(crate) type DssDocumentPurger = DocumentPurger<
    LegacyDocumentPurgeRepository,
    SqsDocumentPurgeQueue,
    RedisDocxPartReferences,
    DssEventBroker,
>;

/// Type alias for the authorization service.
pub(crate) type AuthorizationService = MacroAuthorizationServiceImpl<MacroAuthJwtValidator>;

pub(crate) type AccessRequestsState =
    access_requests_inbound::axum_router::AccessRequestsRouterState<
        access_requests_outbound::postgres::PgRequestRepository,
        EntityAccessService,
        access_requests_core::ports::SystemClock,
        AuthorizationService,
    >;

/// Type alias for the documents router state.
pub(crate) type DocumentsState = DocumentRouterState<
    DocumentService,
    EntityAccessService,
    AuthorizationService,
    documents_outbound::adapters::ClientDocumentAdapters,
>;

/// Concrete project service wired into DSS.
pub(crate) type ProjectService = ProjectServiceImpl<
    PgProjectRepo<PgBotsRepo>,
    S3ProjectUploadAdapter,
    DynamoBulkUploadAdapter,
    ShaCountAdapter,
    EntityAccessManagementService,
    SqsProjectSearchIndexer<DssEventBroker>,
    crate::outbound::filed_items::FiledItemsUnfilerAdapter,
    DssEventBroker,
>;

/// Type alias for the projects router state.
pub(crate) type ProjectsState =
    ProjectRouterState<ProjectService, EntityAccessService, AuthorizationService>;

/// Type alias for the legacy channel list service.
pub(crate) type DssChannelListService =
    ChannelListServiceImpl<PgChannelsRepo, PgChannelsRepo, FrecencyPgStorage>;

/// Type alias for the legacy channel list router state.
pub(crate) type DssChannelListState =
    ChannelListRouterState<DssChannelListService, AuthorizationService>;

/// Type alias for the channels service wired into DSS.
pub(crate) type DssChannelService = ChannelServiceImpl<
    PgChannelsRepo,
    SpawnedChannelEventDispatcher<
        ChannelSideEffectService<
            PgChannelSideEffectContext,
            ConnectionGatewayChannelRealtimePublisher,
            NotificationChannelSender<
                NotificationIngressType,
                NotificationReaderCompletion<
                    agent_tools::ToolNotificationService,
                    notification_outbound::withdrawal::PgNotificationWithdrawal,
                >,
            >,
            ContactsChannelDispatcher<
                ListWritesGate<SqsContactsIngress<SqsContactsQueue>, FeatureFlagsClient>,
            >,
            DssEventBroker,
        >,
    >,
    PgChannelReferenceSharePermissions<EntityAccessService>,
    channels_outbound::static_file_pictures::StaticFileChannelPictures,
>;

/// Type alias for the channels router state.
pub(crate) type DssChannelsState =
    ChannelsRouterState<DssChannelService, EntityAccessService, AuthorizationService>;

/// Type alias for the bots service wired into DSS.
pub(crate) type DssBotService = BotServiceImpl<
    PgBotsRepo,
    DssEventBroker,
    DssHarnessService,
    agent_tools::ConnectorsAppCatalog<integrations_core::mcp_runtime::Connectors>,
>;

/// Type alias for the bots router state.
pub(crate) type DssBotsState =
    BotsRouterState<DssBotService, EntityAccessService, AuthorizationService>;

/// Type alias for the harnesses service wired into DSS.
pub(crate) type DssHarnessService = harnesses_core::service::HarnessServiceImpl<
    harnesses_outbound::pg_harness_repo::PgHarnessRepo,
    hosted_runtimes_outbound::pg::PgComputerAgents,
>;

/// Type alias for the harnesses router state.
pub(crate) type DssHarnessesState =
    harnesses_inbound::axum_router::HarnessesRouterState<DssHarnessService, AuthorizationService>;

/// The agent permissions service wired into DSS: policies in MacroDB, agents
/// from the bots service, never one on an agent teammate's computer.
pub(crate) type DssAgentPermissionsService =
    agent_permissions_core::service::AgentPermissionsService<
        agent_permissions_outbound::pg::PgPolicyStore,
        agent_permissions_core::memory_catalog::MemoryCatalog,
        crate::outbound::agent_permissions_directory::BotsPermissionDirectory<
            DssBotService,
            DssHarnessService,
        >,
    >;

/// Type alias for the agent permissions router state: its routes answer
/// only callers with `enable-agent-permissions` on (PostHog, cached).
pub(crate) type DssAgentPermissionsState =
    agent_permissions_inbound::axum_router::AgentPermissionsRouterState<
        DssAgentPermissionsService,
        AuthorizationService,
        agent_permissions_outbound::flag::PermissionsFlag<
            feature_flags_outbound::FeatureFlagsClient,
        >,
    >;

/// Type alias for the channel bot webhook router state.
pub(crate) type DssChannelBotWebhookState =
    ChannelBotWebhookRouterState<DssBotService, EntityAccessService, AuthorizationService>;

/// Shared messages use the same parent access and authentication services as DSS.
pub(crate) type DssMessagesState =
    messages_inbound::axum_router::MessagesRouterState<EntityAccessService, AuthorizationService>;

/// Document discussion delivery shared by the message service and PDF annotation edits.
pub(crate) type DssDiscussionDelivery = messages_core::delivery::DiscussionDelivery<
    messages_outbound::pg_discussion_context::ParentDiscussionContext<
        project_outbound::InitiativeMessageParentReader<project_outbound::PgInitiativeRepo>,
        PropertiesService,
    >,
    messages_outbound::entity_access_audience::EntityAccessMessageAudience<EntityAccessService>,
    messages_outbound::connection_gateway::ConnectionGatewayMessages,
    messages_outbound::notification_sender::MessageNotificationSender<NotificationIngressType>,
    messages_outbound::pg_discussion_context::PgDiscussionContext,
>;

/// PDF annotation geometry edits and deletes authorized through document access.
pub(crate) type DssAnnotationService = messages_core::annotations::AnnotationService<
    messages_outbound::pg_annotation_repo::PgAnnotationRepository,
    EntityAccessService,
    DssDiscussionDelivery,
>;

/// Type alias for the call connection service.
pub(crate) type CallConnectionService =
    ConnectionServiceImpl<EntityAccessService, ConnectionGatewayImpl>;

/// Type alias for the VoIP push sender (optional at runtime via `Option`).
pub(crate) type DssVoipPushSender = Option<
    notification_core::service::VoipPushServiceImpl<
        notification_outbound::repository::DbNotificationRepository<sqlx::PgPool>,
        notification_outbound::mobile::MobilePushAdapter<aws_sdk_sns::Client>,
    >,
>;

/// Type alias for the call service.
pub(crate) type DssCallService = CallServiceImpl<
    PgCallRepo,
    LivekitRtcClient,
    CallConnectionService,
    EntityAccessService,
    NotificationIngressType,
    Option<call_outbound::s3_recording_storage::S3RecordingStorage>,
    call_outbound::ai_call_summarizer::AiCallSummarizer,
    DssVoipPushSender,
    call_outbound::pg_voice_repo::PgVoiceRepo,
    DssEventBroker,
>;

/// Type alias for the call router state.
pub(crate) type DssCallState =
    CallRouterState<DssCallService, EntityAccessService, AuthorizationService>;

/// Type alias for the call webhook router state.
pub(crate) type DssCallWebhookState = WebhookRouterState<DssCallService>;

/// Type alias for the internal call router state.
pub(crate) type DssCallInternalState = InternalCallRouterState<DssCallService>;

/// Chat service used by the unified entity mutation adapter and owner-checked
/// permanent deletes. It publishes chat lifecycle events, which is how search,
/// activity and event subscribers learn a chat changed or is gone.
pub(crate) type DssChatMutationService = ai_chat_core::service::ChatServiceImpl<
    ai_chat_outbound::postgres::PgChatRepo<PgBotsRepo>,
    (),
    EntityAccessManagementService,
    DssEventBroker,
>;

/// State of `Cleanup/PurgeOwnedEntity`.
pub(crate) type DssOwnedPurgeState =
    crate::rpc::OwnedPurgeState<DssDocumentPurger, DssChatMutationService, ProjectService>;

/// Concrete unified entity mutation service wired into GraphQL.
pub(crate) type DssEntityMutationService =
    crate::service::entity_mutation::DssEntityMutationService<
        DocumentService,
        DssChatMutationService,
        DssChannelService,
        DssCallService,
        DssEmailService,
        ProjectService,
        DatabasesServiceType,
        FormsServiceType,
        EntityAccessService,
        crate::outbound::entity_mutation::DssEntityLifecycleAdapter<DssEventBroker>,
        InitiativeServiceType,
    >;

/// Type alias for the favorites service.
pub(crate) type FavoritesServiceType = FavoritesServiceImpl<PgFavoritesRepo>;

/// Authorized favorites mutation service wired into GraphQL.
pub(crate) type FavoritesMutationServiceType =
    FavoritesMutationServiceImpl<FavoritesServiceType, EntityAccessService>;

/// Type alias for the channel labels service.
pub(crate) type ChannelLabelsServiceType = ChannelLabelsServiceImpl<PgChannelLabelsRepo>;

/// Type alias for the channel labels router state.
pub(crate) type DssChannelLabelsState =
    ChannelLabelsRouterState<ChannelLabelsServiceType, EntityAccessService, AuthorizationService>;

/// Type alias for the time tracking service.
pub(crate) type TimeTrackingServiceType = time_tracking_core::service::TimeTrackingServiceImpl<
    time_tracking_outbound::pg_time_repo::PgTimeTrackingRepository,
    EntityAccessService,
    time_tracking_outbound::kafka_events::BrokerTimeEntryEventPublisher<DssEventBroker>,
    time_tracking_outbound::gateway_updates::GatewayTimeTrackingUpdates,
>;

/// Type alias for the time tracking router state.
pub(crate) type DssTimeTrackingState = time_tracking_inbound::axum_router::TimeTrackingRouterState<
    TimeTrackingServiceType,
    EntityAccessService,
    AuthorizationService,
>;

/// Type alias for the time report service.
pub(crate) type TimeReportServiceType = time_tracking_core::report_service::TimeReportServiceImpl<
    time_tracking_outbound::pg_report_repo::PgTimeReportRepository,
    EntityAccessService,
    time_tracking_outbound::project_tasks::SystemPropertyProjectTasks<
        system_properties_core::service::SystemPropertiesServiceImpl<
            system_properties_outbound::pgpool::PgSystemPropertiesRepository,
        >,
    >,
>;

/// Type alias for the time report router state.
pub(crate) type DssTimeReportState = time_tracking_inbound::report_router::TimeReportRouterState<
    TimeReportServiceType,
    EntityAccessService,
    AuthorizationService,
>;

/// Type alias for the favorites router state.
pub(crate) type DssFavoritesState =
    FavoritesRouterState<FavoritesServiceType, EntityAccessService, AuthorizationService>;

/// Type alias for the account manager service.
pub(crate) type AccountManagerServiceType = AccountManagerServiceImpl<
    PgAccountManagerRepo,
    DmAccountManagerDelivery<DssChannelService, EntityAccessService>,
    IngressAccountManagerNotifier<NotificationIngressType, DssChannelService>,
>;

/// Type alias for the account manager router state.
pub(crate) type DssAccountManagerState =
    AccountManagerRouterState<AccountManagerServiceType, AuthorizationService, EntityAccessService>;

/// Type alias for the user API key service.
pub(crate) type UserApiKeyServiceType = UserApiKeyServiceImpl<PgUserApiKeysRepo>;

/// Type alias for the user API key router state.
pub(crate) type DssUserApiKeyState =
    UserApiKeyRouterState<UserApiKeyServiceType, AuthorizationService>;

/// Type alias for the databases service.
pub(crate) type DatabasesServiceType =
    PgDatabasesService<GatewayTableEventPublisher, DssEventBroker, EntityAccessService>;

/// HTTP SQL queries over the same database, access and Soup services.
pub(crate) type DssSqlState = database_sql_runner_inbound::axum_router::SqlRouterState<
    DatabasesServiceType,
    EntityAccessService,
    DssSoupService,
    DssContactReads,
    AuthorizationService,
>;

/// Contact reads that follow each viewer's `contacts-list-reads` flag between
/// the legacy graph and the list-aware tables.
pub(crate) type DssContactReads = contacts_core::list_reads::FlaggedContactReads<
    contacts_core::service::ContactsDomainService<
        contacts_outbound::repository::DbContactsRepository,
        Option<contacts_outbound::gateway::ConnectionGatewayNotifier>,
    >,
    contacts_outbound::repository::DbContactsRepository,
    feature_flags_outbound::FeatureFlagsClient,
>;

/// Type alias for the databases router state.
pub(crate) type DssDatabasesState =
    DatabasesRouterState<DatabasesServiceType, EntityAccessService, AuthorizationService>;

/// Webhooks insert rows through the databases domain service, so they keep its validation and events.
pub(crate) type DatabaseWebhooksServiceType =
    database_webhooks_outbound::wiring::PgDatabaseWebhooksService<
        DatabasesServiceType,
        EntityAccessService,
    >;

/// Webhooks use the same authentication and entity-access services as databases.
pub(crate) type DssDatabaseWebhooksState =
    database_webhooks_inbound::axum_router::DatabaseWebhooksRouterState<
        DatabaseWebhooksServiceType,
        EntityAccessService,
        AuthorizationService,
    >;

/// Forms compose the databases domain service, so row writes retain its validation and events.
pub(crate) type FormsServiceType = forms_outbound::wiring::PgFormsService<
    DatabasesServiceType,
    EntityAccessService,
    forms_outbound::gateway_event_publisher::GatewayFormEventPublisher,
    DssEventBroker,
    CollabSurfaceServiceType,
>;

/// Artifacts: versions in Postgres, files in the document bucket, documents
/// through the documents domain, rolled out by `enable-artifacts`.
pub(crate) type ArtifactServiceType = artifacts_core::service::ArtifactService<
    artifacts_outbound::pg_versions::PgArtifactVersions,
    artifacts_outbound::s3_objects::S3ArtifactObjects,
    crate::outbound::artifacts::DssArtifactDocuments,
    artifacts_outbound::flagged_rollout::FlaggedArtifacts<
        feature_flags_outbound::FeatureFlagsClient,
    >,
>;

/// The `/artifacts` routes' state.
pub(crate) type DssArtifactsState = artifacts_inbound::axum_router::ArtifactsRouterState<
    ArtifactServiceType,
    crate::outbound::artifacts::DssArtifactDocuments,
    EntityAccessService,
    AuthorizationService,
>;

/// Unified Office runtime (`.docx`, `.pptx`, `.xlsx`, `.xlsm`) backed by Postgres document
/// metadata, read-only legacy S3 archives, `sync_service`, private document-scoped S3 assets,
/// and a bounded Tokio `spawn_blocking` executor.
pub(crate) type DssOfficeRuntime = office_runtime_core::OfficeDocumentRuntime<
    office_runtime_outbound::DocumentsCoreOfficeRepo<PgDocumentRepo<PgBotsRepo>>,
    office_runtime_outbound::S3LegacyOfficeArchive,
    office_runtime_outbound::SyncServiceOfficeRoom,
    office_assets_outbound::DocumentS3AssetBlobStore,
    office_runtime_outbound::TokioBlockingComputeExecutor,
>;

/// The `/documents/{document_id}/office/*` routes' state.
pub(crate) type DssOfficeRuntimeState = office_runtime_inbound::OfficeRuntimeRouterState<
    DssOfficeRuntime,
    office_runtime_inbound::DocumentServiceLookup<DocumentService>,
    EntityAccessService,
    AuthorizationService,
>;

/// Forms use the same authentication and entity-access services as databases.
pub(crate) type DssFormsState = forms_inbound::axum_router::FormsRouterState<
    FormsServiceType,
    EntityAccessService,
    AuthorizationService,
>;

/// Database onboarding composes transaction-capable owning domain adapters.
pub(crate) type DssDatabaseStarterState =
    databases_inbound::starter_router::DatabaseStarterRouterState<
        databases_core::starter::DatabaseStarterServiceImpl<
            databases_outbound::pg_starter::PgDatabaseStarterRepo<
                properties_outbound::properties_pg_repo::PropertiesPgRepo,
            >,
            DssEventBroker,
        >,
        AuthorizationService,
    >;

/// HTTP-only authorization adapter: revalidates notification recipients. DSS
/// never authorizes worker targets; that capability fails closed here.
pub(crate) struct SlackAdminAuthorizer(
    pub Arc<EntityAccessService>,
    pub entity_access_outbound::PgAccessRepository,
);

impl slack_integration_core::ports::ImportProgressAccess for SlackAdminAuthorizer {
    async fn participating_targets(
        &self,
        viewer: &macro_user_id::user_id::MacroUserIdStr<'_>,
        targets: &[uuid::Uuid],
    ) -> slack_integration_core::ports::PortResult<Vec<uuid::Uuid>> {
        use entity_access_core::ports::AccessRepository as _;
        self.1
            .check_user_channel_membership(Some(&viewer.0), targets)
            .await
            .map_err(|error| {
                rootcause::Report::new(error)
                    .context(slack_integration_core::models::ImportError::Retryable)
            })
    }
}

impl slack_integration_core::ports::ImportAuthorizer for SlackAdminAuthorizer {
    async fn require_admin(
        &self,
        team: slack_integration_core::models::TeamId,
        user: &macro_user_id::user_id::MacroUserIdStr<'_>,
    ) -> slack_integration_core::ports::PortResult<()> {
        use {
            entity_access_core::models::AdminTeamRole, entity_access_core::models::EntityType,
            entity_access_core::ports::EntityAccessService as _,
        };
        self.0
            .generate_entity_access_receipt::<AdminTeamRole>(
                &user.0,
                None,
                &team.to_string(),
                EntityType::Team,
            )
            .await
            .map_err(|_| slack_integration_core::models::ImportError::AdminRequired)?;
        Ok(())
    }

    async fn require_target(
        &self,
        _: slack_integration_core::models::TeamId,
        _: &macro_user_id::user_id::MacroUserIdStr<'_>,
        _: &slack_integration_core::models::ConversationMetadata,
        _: uuid::Uuid,
    ) -> slack_integration_core::ports::PortResult<()> {
        Err(slack_integration_core::models::ImportError::Unavailable.into())
    }
}

pub(crate) type SlackService = slack_integration_core::service::SlackImportService<
    slack_integration_outbound::pg_slack_import_repo::PgSlackImportRepo,
    slack_integration_outbound::s3_storage::S3ImportStorage,
    slack_integration_outbound::import_ledger::CanonicalImportLedger<
        import_outbound::pg_import_repo::PgImportRepo,
    >,
    slack_integration_outbound::gateway_notifier::GatewayImportNotifier,
    SlackAdminAuthorizer,
    Box<dyn Fn(slack_integration_core::models::TeamId) -> bool + Send + Sync>,
>;

pub(crate) type DssSlackState = slack_integration_inbound::axum_router::SlackRouterState<
    SlackService,
    EntityAccessService,
    AuthorizationService,
>;

/// Type alias for the reminders service.
pub(crate) type RemindersServiceType =
    reminders_core::email_followup::reminder_service::EmailRemindersService<
        PgRemindersRepo,
        DssEmailService,
        reminders_core::ports::SystemClock,
        EntityAccessService,
    >;

/// Type alias for the reminders router state.
pub(crate) type DssRemindersState =
    RemindersRouterState<RemindersServiceType, EntityAccessService, AuthorizationService>;

/// Initiative description surfaces, backed by the shared collab-surface service.
pub(crate) type InitiativeDescriptionSurfacesType =
    initiative_description::InitiativeDescriptionSurfacesAdapter<CollabSurfaceServiceType>;

/// Type alias for the initiative service.
pub(crate) type InitiativeServiceType =
    InitiativeServiceImpl<PgInitiativeRepo, InitiativeDescriptionSurfacesType>;

/// Type alias for the initiative router state.
pub(crate) type DssInitiativeState =
    InitiativeRouterState<InitiativeServiceType, EntityAccessService, AuthorizationService>;

/// Type alias for the initiative history router state.
pub(crate) type DssInitiativeActivityState =
    project_inbound::axum_router::InitiativeActivityRouterState<
        activity_outbound::pg_activity_repo::PgActivityRepo,
        EntityAccessService,
        AuthorizationService,
    >;

/// Type alias for the collab-surface service.
pub(crate) type CollabSurfaceServiceType = collab_surface_outbound::PgCollabSurfaceService<
    forms_outbound::collaborative_layout::RepositoryFormIds<
        forms_outbound::pg_forms_repo::PgFormsRepo,
    >,
>;

/// Type alias for the collab-surface router state.
pub(crate) type DssCollabSurfaceState =
    CollabSurfaceRouterState<CollabSurfaceServiceType, EntityAccessService, AuthorizationService>;

/// Type alias for the foreign entity service.
pub(crate) type ForeignEntityServiceType = ForeignEntityServiceImpl<PgForeignEntityRepo>;

/// Type alias for the foreign entity router state.
pub(crate) type DssForeignEntityState =
    ForeignEntityRouterState<ForeignEntityServiceType, EntityAccessService, AuthorizationService>;

/// Type alias for the GitHub pull request service.
pub(crate) type GithubPullRequestServiceType =
    GithubPullRequestServiceImpl<ForeignEntityServiceType, PgGithubPullRequestRepo>;

/// Type alias for the GitHub pull request router state.
pub(crate) type DssGithubPullRequestState = GithubPullRequestRouterState<
    GithubPullRequestServiceType,
    EntityAccessService,
    AuthorizationService,
>;

/// Type alias for the store of GitHub pull request changesets and their patches.
pub(crate) type GithubPullRequestChangesetStoreType = GithubPullRequestChangesetStore<
    GithubPullRequestDiffClient<PgGithubSyncRepo, GithubSyncClientImpl>,
    PgGithubPullRequestRepo,
    S3GithubPullRequestPatchStore,
>;

/// Type alias for the GitHub pull request changes router state.
pub(crate) type DssGithubPullRequestChangesState = GithubPullRequestChangesRouterState<
    GithubPullRequestChangesServiceImpl<
        GithubPullRequestServiceType,
        GithubPullRequestChangesetStoreType,
    >,
    EntityAccessService,
    AuthorizationService,
>;

/// Type alias for the GitHub pull request image router state.
pub(crate) type DssGithubPullRequestImagesState = GithubPullRequestImagesRouterState<
    GithubPullRequestImagesServiceImpl<
        GithubPullRequestServiceType,
        GithubPullRequestImageClient<PgGithubSyncRepo, GithubSyncClientImpl>,
    >,
    EntityAccessService,
    AuthorizationService,
>;

/// Type alias for the github sync service.
pub(crate) type GithubSyncServiceType = GithubSyncServiceImpl<
    DocumentService,
    PgGithubSyncRepo,
    GithubSyncClientImpl,
    GithubPullRequestServiceType,
    NotificationIngressType,
    ConnectionGatewayGithubRealtime,
>;

/// Type alias for the GitHub pull request index service.
pub(crate) type GithubPullRequestIndexServiceType =
    PullRequestIndexService<PgGithubSyncRepo, GithubSyncClientImpl, GithubPullRequestServiceType>;

/// Type alias for the GitHub pull request index router state.
pub(crate) type DssGithubPullRequestIndexState =
    PullRequestIndexRouterState<GithubPullRequestIndexServiceType, AuthorizationService>;

/// Type alias for the cal.com webhook service.
pub(crate) type CalWebhookServiceType = CalWebhookServiceImpl<AnalyticsClientSink>;

/// Type alias for the cal.com webhook router state.
pub(crate) type DssCalWebhookState = CalWebhookRouterState<CalWebhookServiceType>;

/// Type alias for the product webhook service.
pub(crate) type DssWebhookService =
    WebhookServiceImpl<PgWebhookRepo, ReqwestWebhookValidationClient, DssEventBroker>;

/// Type alias for the product webhook rate limiter.
pub(crate) type DssWebhookRateLimiter = rate_limit_core::RateLimitServiceImpl<
    rate_limit_outbound::redis::RedisRateLimitAdapter<redis::Client>,
>;

/// Type alias for the product webhook router state.
pub(crate) type DssWebhookState =
    MacroWebhookRouterState<DssWebhookService, DssWebhookRateLimiter, AuthorizationService>;

/// Type alias for the internal MCP Events subscription service.
pub(crate) type DssMcpSubscriptionService =
    webhook_core::mcp::service::McpEventSubscriptionServiceImpl<
        webhook_outbound::PgMcpSubscriptionRepository,
        ReqwestWebhookValidationClient,
        webhook_outbound::KmsMcpSecretCipher<macro_kms::AwsKms>,
        webhook_outbound::RateLimitedMcpVerifications<DssWebhookRateLimiter>,
        webhook_outbound::FlaggedMcpEvents<FeatureFlagsClient>,
    >;

/// Type alias for the internal MCP Events subscription router state.
pub(crate) type DssMcpSubscriptionState = webhook_inbound::mcp_router::McpSubscriptionRouterState<
    DssMcpSubscriptionService,
    AuthorizationService,
>;

/// Type alias for the dictation router state; shares the webhook Redis limiter.
pub(crate) type DssDictationState = dictation_inbound::axum_router::DictationRouterState<
    dictation_core::DictationServiceImpl<
        dictation_outbound::WhisperTranscriber,
        dictation_outbound::SymphoniaRecordingInspector,
    >,
    DssWebhookRateLimiter,
    AuthorizationService,
>;

#[derive(Clone, FromRef)]
pub(crate) struct ApiContext {
    pub search_term_matching: Arc<dyn search_service_core::term_matching::TermMatchingRollout>,
    /// Each caller's unified search lane, shared by both search mounts.
    pub search_lanes: Arc<search_service_core::search_lanes::SearchLanes>,
    /// Whether the index a sender search's window reads is ready on the
    /// read-only pool, shared by both search mounts.
    pub window_indexes: search_service_outbound::email_search::WindowIndexes,
    /// The search allowance each account's user API keys share, in Redis.
    pub api_key_search_buckets: Arc<dyn search_service_core::search_allowance::SearchTokenBuckets>,
    /// The people a name typed after a search operator names, by the same
    /// per-viewer directory reads as `contactsNamedBy`.
    pub search_people_names: Arc<dyn search_service_core::operator_names::SearchPeopleNames>,
    pub passwords_state: passwords_inbound::router::PasswordRouterState<AuthorizationService>,
    pub passwords_agent_state:
        passwords_inbound::agent_router::AgentRouterState<AuthorizationService>,
    pub agent_approvals_state:
        agent_approvals_inbound::router::ApprovalRouterState<AuthorizationService>,
    pub dictation_state: DssDictationState,
    pub db: PgPool,
    pub readonly_db: ReadOnlyPool,
    pub redis_client: Arc<Redis>,
    pub s3_client: Arc<S3>,
    pub github_sync_service: Arc<GithubSyncServiceType>,
    pub github_pull_request_index_state: DssGithubPullRequestIndexState,
    pub github_pull_request_state: DssGithubPullRequestState,
    pub github_pull_request_changes_state: DssGithubPullRequestChangesState,
    pub github_pull_request_images_state: DssGithubPullRequestImagesState,
    pub dynamodb_client: Arc<DynamodbClient>,
    pub dynamo_db: aws_sdk_dynamodb::Client,
    pub soup_router_state: DssSoupState,
    pub graphql_soup_schema: DssGraphqlSoupSchema,
    pub agent_session_log_subscriptions: complete_graph::AgentSessionLogSubscriptions,
    pub agent_session_activity_subscriptions: complete_graph::AgentSessionActivitySubscriptions,
    pub ai_usage_subscriptions: graphql_ai_usage::AiUsageSubscriptions,
    pub graphql_notification_reader: Arc<agent_tools::ToolNotificationService>,
    pub graphql_notification_writer: Arc<GraphqlNotificationWriter>,
    pub activity_reader: DssActivityReader,
    pub graphql_entity_mutation_service: Arc<DssEntityMutationService>,
    pub favorites_state: DssFavoritesState,
    pub favorites_service: Arc<FavoritesServiceType>,
    pub favorites_mutation_service: Arc<FavoritesMutationServiceType>,
    pub channel_labels_state: DssChannelLabelsState,
    #[from_ref(skip)]
    pub channel_sections_state: DssChannelLabelsState,
    pub time_tracking_state: DssTimeTrackingState,
    pub time_report_state: DssTimeReportState,
    pub user_api_key_state: DssUserApiKeyState,
    pub account_manager_state: DssAccountManagerState,
    pub reminders_state: DssRemindersState,
    pub access_requests_state: AccessRequestsState,
    pub slack_state: DssSlackState,
    pub external_chat_state: crate::external_chat::State,
    pub initiative_state: DssInitiativeState,
    /// Shared initiative service used by project-template application.
    pub initiative_service: Arc<InitiativeServiceType>,
    /// Shared ledger and bounded, separate guard pool for template application.
    pub project_template_applications:
        Arc<project_templates_outbound::application::PgProjectApplications>,
    /// The `enable-whole-day-dates` rollout for whole days a template writes.
    pub whole_day_dates: Arc<dyn properties_core::ports::WholeDayDates>,
    pub initiative_activity_state: DssInitiativeActivityState,
    pub graphql_crm_context: graphql_crm::CrmGraphqlContext,
    pub graphql_crm_mutation_context: graphql_crm::CrmMutationContext,
    pub graphql_initiative_context: graphql_initiative::InitiativeGraphqlContext,
    pub graphql_time_tracking_context: graphql_time_tracking::TimeTrackingGraphqlContext,
    /// An agent teammate's mailbox for its team's admins, read through
    /// email_service.
    pub graphql_team_agent_mail_context: graphql_team_agent_mail::TeamAgentMailGraphqlContext,
    pub graphql_passwords_context: graphql_passwords::PasswordsGraphqlContext,
    /// This process's fan-out of agent mail hints, for
    /// `teamAgentMailUpdates`.
    pub graphql_team_agent_mail_hints: graphql_team_agent_mail::TeamAgentMailHints,
    pub graphql_password_vault_hints: graphql_passwords::PasswordVaultHints,
    pub graphql_time_report_context: graphql_time_tracking::TimeReportGraphqlContext,
    pub graphql_database_rows_context: graphql_databases::DatabaseRowsGraphqlContext,
    /// The databases service's cross-database row search capability.
    pub graphql_database_row_search_context: graphql_databases::DatabaseRowSearchGraphqlContext,
    /// The databases service's reads of the rows that reference a project.
    pub graphql_database_references_context: graphql_databases::DatabaseReferencesGraphqlContext,
    pub graphql_scheduled_action_context: graphql_scheduled_action::ScheduledActionGraphqlContext,
    pub graphql_contacts_context: graphql_contacts::ContactsGraphqlContext,
    pub graphql_calendar_context: graphql_calendar::CalendarGraphqlContext,
    pub graphql_calendar_mutation_context: graphql_calendar::CalendarGraphqlMutationContext,
    pub graphql_work_feed_context: complete_graph::WorkFeedGraphqlContext,
    pub graphql_notification_inbox_context: complete_graph::NotificationInboxGraphqlContext,
    pub graphql_active_notification_ids_context:
        complete_graph::ActiveNotificationIdsGraphqlContext,
    pub graphql_initiative_entity_loader: graphql_initiative::InitiativeEntityLoader,
    pub graphql_agent_session_entity_loader: graphql_soup::AgentSessionEntityLoader,
    /// Focus reads for the GraphQL `emailFocus` list and thread `focus` field.
    pub email_focus_reader: Arc<dyn complete_graph::EmailFocusReader>,
    pub graphql_primary_soup_item_loader: graphql_soup::PrimarySoupItemLoader,
    /// The Soup lists with their channels read from the primary, for pages
    /// that ask `channelReads: PRIMARY`.
    pub graphql_primary_channel_soup: graphql_soup::PrimaryChannelSoup<
        <DssGraphqlSoupSchema as complete_graph::SoupSchemaService>::Service,
    >,
    /// The Soup lists on the sync stream's own replica connections, for
    /// stream pages only.
    pub graphql_sync_stream_soup: graphql_soup::SyncStreamSoup<
        <DssGraphqlSoupSchema as complete_graph::SoupSchemaService>::Service,
    >,
    pub graphql_soup_item_loader: graphql_soup::SoupItemDataLoader,
    pub databases_state: DssDatabasesState,
    pub sql_state: DssSqlState,
    pub database_webhooks_state: DssDatabaseWebhooksState,
    pub forms_state: DssFormsState,
    pub artifacts_state: DssArtifactsState,
    pub office_runtime: Arc<DssOfficeRuntime>,
    pub office_runtime_state: DssOfficeRuntimeState,
    pub database_starter_state: DssDatabaseStarterState,
    pub collab_surface_state: DssCollabSurfaceState,
    pub foreign_entity_state: DssForeignEntityState,
    pub macro_event_broker: DssEventBroker,
    pub sqs_client: Arc<sqs_client::SQS>,
    pub document_purger: Arc<DssDocumentPurger>,
    pub contacts_ingress: Arc<SqsContactsIngress<SqsContactsQueue>>,
    pub notification_ingress_service: Arc<NotificationIngressType>,
    pub conn_gateway_client: Arc<ConnectionGatewayClient>,
    /// The saved-view service behind GraphQL, the REST definitions routes and
    /// the legacy `/saved_views` routes.
    pub saved_views: Arc<crate::service::saved_views::DssSavedViewService>,
    pub sync_service_client: Arc<SyncServiceClient>,
    pub sync_sessions: document_sync_router_inbound::session::SyncSessionFactory<
        document_sync_router_outbound::do_downstream::DoDialer,
    >,
    pub system_properties_service: Arc<SystemPropertiesService>,
    pub properties_service: Arc<PropertiesService>,
    /// Live hydrator for database entity-property columns on `DATABASE_ROW` GraphQL edges.
    pub entity_property_hydrator:
        Arc<databases_outbound::pg_entity_property_hydrator::PgEntityPropertyHydrator>,
    /// Authenticated task completion settings, independent of the generic properties service.
    pub task_settings_state: TaskSettingsHandlerState,
    pub status_options_state: StatusOptionsHandlerState,
    /// Dependency storage shared by request-scoped loaders and realtime fanout.
    pub task_dependency_repository:
        properties_outbound::task_dependency_state::PgTaskDependencyStateRepository,
    pub opensearch_client: Arc<OpensearchClient>,
    pub authorization_state: MacroAuthorizationState<AuthorizationService>,
    pub jwt_validation_args: JwtValidationArgs,
    pub config: Arc<Config>,
    pub dss_auth_key: DocumentStorageServiceAuthKey,
    // Shared frecency storage.
    pub frecency_storage: FrecencyPgStorage,
    /// Legacy channel list router state.
    pub channel_list_state: DssChannelListState,
    pub entity_access_service: Arc<EntityAccessService>,
    pub calendar_state: DssCalendarState,
    pub calendar_join_request_state: DssCalendarJoinRequestState,
    pub documents_state: DocumentsState,
    pub projects_state: ProjectsState,
    pub channels_state: DssChannelsState,
    pub messages_state: DssMessagesState,
    pub guest_chat_service: Arc<dyn messages_core::service::guest_chat::GuestChatApi>,
    pub annotation_service: Arc<DssAnnotationService>,
    /// Shared channel service, for calling channel domain operations outside
    /// the channels router (starter-doc seeding records mention backlinks).
    pub channel_service: Arc<DssChannelService>,
    pub bots_state: DssBotsState,
    pub harnesses_state: DssHarnessesState,
    pub agent_permissions_state: DssAgentPermissionsState,
    pub channel_bot_webhook_state: DssChannelBotWebhookState,
    pub call_state: DssCallState,
    pub call_webhook_state: DssCallWebhookState,
    pub call_public_rate_limiter: DssWebhookRateLimiter,
    /// Redis counters behind each user's streamed sync budget, over one
    /// shared connection: every stream page charges it.
    pub sync_stream_budget:
        rate_limit_outbound::redis::RedisRateLimitAdapter<redis::aio::ConnectionManager>,
    /// The operator's switch that turns the streamed sync off.
    pub sync_stream_switch: std::sync::Arc<
        crate::api::graphql_soup::stream::switch::SyncStreamSwitch<FeatureFlagsClient>,
    >,
    pub webhook_state: DssWebhookState,
    pub mcp_subscription_state: DssMcpSubscriptionState,
    pub call_internal_state: DssCallInternalState,
    pub cal_webhook_state: DssCalWebhookState,
    pub entity_access_management_service: EntityAccessManagementService,
    pub crm_state: DssCrmState,
    pub owned_purge_state: DssOwnedPurgeState,
    pub pipeline_state: DssPipelineState,
    pub pipeline_workflow_state: DssPipelineWorkflowState,
    pub merge_state: DssMergeState,
    pub removal_state: DssRemovalState,
}

env_var! {
    #[derive(Clone)]
    pub struct DocumentStorageServiceAuthKey;
}

impl From<&ApiContext> for PropertiesHandlerState {
    fn from(ctx: &ApiContext) -> Self {
        PropertiesHandlerState::new(
            ctx.properties_service.clone(),
            ctx.entity_access_service.clone(),
            ctx.authorization_state.clone(),
        )
        .with_managed_team_definitions(managed_team_property_definitions())
    }
}

/// Team property definitions another feature owns, which the generic property
/// writes (REST and GraphQL) refuse: the CRM's "Deal Stage", which companies
/// held their own Stage on, stays as it is until the cleanup release drops it.
pub(crate) fn managed_team_property_definitions() -> [String; 1] {
    [crm_core::stages::CRM_TEAM_STAGE_DEFINITION_NAME.to_string()]
}

impl FromRef<ApiContext> for PropertiesHandlerState {
    fn from_ref(ctx: &ApiContext) -> Self {
        PropertiesHandlerState::from(ctx)
    }
}

pub(crate) type DssSearchAdapters = PgSearchAdapters<
    AuthorizationService,
    crm_core::search_service::CrmSearchServiceImpl<
        crm_outbound::search_repo::CrmSearchRepositoryImpl,
    >,
>;

impl From<&ApiContext> for SearchHandlerState<DssSearchAdapters> {
    fn from(ctx: &ApiContext) -> Self {
        let calendar_event_labels = Arc::new(CalendarService::new(PgCalendarRepository::new(
            ctx.readonly_db.0.clone(),
        ))) as Arc<dyn CalendarEventLabelReader>;
        SearchHandlerState {
            db: ctx.readonly_db.clone(),
            channel_names: Arc::new(PgChannelNames::new(ctx.readonly_db.0.clone()))
                as Arc<dyn ChannelNames<Err = sqlx::Error>>,
            opensearch_client: ctx.opensearch_client.clone(),
            entity_access_service: ctx.entity_access_service.clone(),
            authorization_state: ctx.authorization_state.clone(),
            calendar_search_enabled: ctx.config.calendar_search_enabled,
            calendar_event_labels: calendar_event_labels.clone(),
            thread_summaries: Arc::new(PgThreadSummaries::new(ctx.readonly_db.0.clone()))
                as Arc<dyn ThreadSummaryReader<Err = ThreadSummaryError>>,
            term_matching_rollout: ctx.search_term_matching.clone(),
            search_lanes: ctx.search_lanes.clone(),
            api_key_search_buckets: ctx.api_key_search_buckets.clone(),
            adapters: PgSearchAdapters {
                authorization: std::marker::PhantomData,
                crm: crm_core::search_service::CrmSearchServiceImpl::new(
                    crm_outbound::search_repo::CrmSearchRepositoryImpl::new(
                        ctx.readonly_db.0.clone(),
                    )
                    .with_access_pool(ctx.db.clone()),
                ),
                db: ctx.readonly_db.clone(),
                opensearch_client: ctx.opensearch_client.clone(),
                window_indexes: ctx.window_indexes.clone(),
                agent_session_search_metadata: Arc::new(AgentSessionSearchMetadataServiceImpl::new(
                    PgAgentSessionRepo::new(
                        ctx.db.clone(),
                        OwnedEntityRegistrar::new(OwnerGrantPolicy::new(PgBotsRepo::new(
                            ctx.db.clone(),
                        ))),
                    ),
                ))
                    as Arc<dyn AgentSessionSearchMetadataService>,
                people_names: ctx.search_people_names.clone(),
                calendar_event_labels,
            },
        }
    }
}

impl FromRef<ApiContext> for crate::api::saved_views::definitions::SavedViewDefinitionsState {
    fn from_ref(ctx: &ApiContext) -> Self {
        Self(ctx.saved_views.clone())
    }
}

impl FromRef<ApiContext> for SearchHandlerState<DssSearchAdapters> {
    fn from_ref(ctx: &ApiContext) -> Self {
        SearchHandlerState::from(ctx)
    }
}

/// `#[derive(FromRef)]` only exposes direct field types, so hand the email
/// router state out of the nested soup router state for email-link extractors
/// that key off `EmailRouterState`.
impl FromRef<ApiContext>
    for email_inbound::axum::previews_router::EmailRouterState<DssEmailService>
{
    fn from_ref(ctx: &ApiContext) -> Self {
        FromRef::from_ref(&ctx.soup_router_state)
    }
}

impl FromRef<ApiContext> for entity_registry_core::NonUserOwners {
    fn from_ref(ctx: &ApiContext) -> Self {
        ctx.documents_state.non_user_owners
    }
}
