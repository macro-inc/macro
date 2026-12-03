use contacts::domain::list_writes::ListWritesGate;
use contacts::domain::service::SqsContactsIngress;
use contacts::outbound::ingress::SqsContactsQueue;
use feature_flags::outbound::posthog::PostHogFeatureFlags;

use crate::{config::Config, service::s3::S3};
use account_manager::{
    domain::service::AccountManagerServiceImpl,
    inbound::axum_router::AccountManagerRouterState,
    outbound::{
        dm_delivery::DmAccountManagerDelivery, pg_account_manager_repo::PgAccountManagerRepo,
    },
};
use axum::extract::FromRef;
use bots::{
    domain::service::BotServiceImpl,
    inbound::{axum_router::BotsRouterState, channel_webhook_router::ChannelBotWebhookRouterState},
    outbound::pg_bots_repo::PgBotsRepo,
};
use cal::{
    domain::service::CalWebhookServiceImpl, inbound::cal_webhook_router::CalWebhookRouterState,
    outbound::analytics_client::AnalyticsClientSink,
};
use calendar_events::{
    domain::{ports::CalendarEventLabelReader, service::CalendarService},
    inbound::axum_router::CalendarRouterState,
    outbound::pg::PgCalendarRepository,
};
use call::{
    domain::service::CallServiceImpl,
    inbound::axum_router::{CallRouterState, InternalCallRouterState, WebhookRouterState},
    outbound::{livekit_rtc_client::LivekitRtcClient, pg_call_repo::PgCallRepo},
};
use channel_labels::{
    domain::service::ChannelLabelsServiceImpl, inbound::axum_router::ChannelLabelsRouterState,
    outbound::pg_channel_labels_repo::PgChannelLabelsRepo,
};
use channels::{
    domain::{
        list_service::ChannelListServiceImpl,
        service::ChannelServiceImpl,
        side_effects::{ChannelSideEffectService, SpawnedChannelEventDispatcher},
    },
    inbound::{axum_router::ChannelsRouterState, list_router::ChannelListRouterState},
    outbound::{
        connection_gateway_realtime::ConnectionGatewayChannelRealtimePublisher,
        contacts_dispatcher::ContactsChannelDispatcher,
        notification_sender::{NotificationChannelSender, NotificationReaderCompletion},
        pg_channel_reference_share_permissions::PgChannelReferenceSharePermissions,
        pg_channels_repo::PgChannelsRepo,
        pg_side_effect_context::PgChannelSideEffectContext,
    },
};
use connection::{
    domain::service::ConnectionServiceImpl,
    outbound::connection_gateway_client::ConnectionGatewayImpl,
};
use connection_gateway_client::client::ConnectionGatewayClient;
use documents_hex::domain::ports::{
    TaskPropertiesPort, credited_task_edit_receipt, task_property_edit_receipt,
};
use documents_hex::domain::purge::DocumentPurger;
use documents_hex::domain::service::DocumentServiceImpl;
use documents_hex::inbound::axum_router::DocumentRouterState;
use documents_hex::outbound::document_purge::{
    LegacyDocumentPurgeRepository, RedisDocxPartReferences, SqsDocumentPurgeQueue,
};
use documents_hex::outbound::pg_document_repo::PgDocumentRepo;
use documents_hex::outbound::s3_upload_url::S3UploadUrlAdapter;
use dynamodb_client::DynamodbClient;
use email::{
    domain::{ports::ReadonlyEmailPreviewAdapter, service::EmailServiceImpl},
    outbound::EmailPgRepo,
};
use entity_access::{
    domain::{
        models::{EditAccessLevel, EntityAccessAuth, EntityAccessReceipt, ViewAccessLevel},
        service::EntityAccessServiceImpl,
    },
    outbound::PgAccessRepository,
};
use favorites::{
    domain::{mutation_service::FavoritesMutationServiceImpl, service::FavoritesServiceImpl},
    inbound::axum_router::FavoritesRouterState,
    outbound::pg_favorites_repo::PgFavoritesRepo,
};
use macro_event_broker::{KafkaEventPublisher, MacroEventBrokerService};
use user_api_key::{
    domain::service::UserApiKeyServiceImpl, inbound::axum_router::UserApiKeyRouterState,
    outbound::pg_user_api_keys_repo::PgUserApiKeysRepo,
};

use agent_session::{
    domain::search::{AgentSessionSearchMetadataService, AgentSessionSearchMetadataServiceImpl},
    outbound::postgres::PgAgentSessionRepo,
};
use collab_surface::inbound::axum_router::CollabSurfaceRouterState;
use databases::{
    inbound::axum_router::DatabasesRouterState,
    outbound::gateway_event_publisher::GatewayTableEventPublisher, wiring::PgDatabasesService,
};
use entity_registry::OwnerGrantPolicy;
use entity_registry_db_utils::OwnedEntityRegistrar;
use foreign_entity::{
    domain::service::ForeignEntityServiceImpl, inbound::axum_router::ForeignEntityRouterState,
    outbound::pg_foreign_entity_repo::PgForeignEntityRepo,
};
use frecency::{domain::services::FrecencyQueryServiceImpl, outbound::postgres::FrecencyPgStorage};
use github::domain::service::{GithubSyncServiceImpl, PullRequestIndexService};
use github::inbound::pull_request_index_router::PullRequestIndexRouterState;
use github::outbound::connection_gateway_realtime::ConnectionGatewayGithubRealtime;
use github::outbound::github_sync_client::GithubSyncClientImpl;
use github::outbound::pg_github_sync_repo::PgGithubSyncRepo;
use github::outbound::pull_request_diff::GithubPullRequestDiffClient;
use github_pull_requests::{
    domain::service::{
        GithubPullRequestChangesServiceImpl, GithubPullRequestChangesetStore,
        GithubPullRequestServiceImpl,
    },
    inbound::{
        axum_router::GithubPullRequestRouterState,
        changes_router::GithubPullRequestChangesRouterState,
    },
    outbound::{
        pg_github_pull_request_repo::PgGithubPullRequestRepo,
        s3_patch_store::S3GithubPullRequestPatchStore,
    },
};
use initiative::{
    domain::service::InitiativeServiceImpl, inbound::axum_router::InitiativeRouterState,
    outbound::PgInitiativeRepo,
};
use macro_auth::middleware::decode_jwt::JwtValidationArgs;
use macro_authorization::{
    MacroAuthJwtValidator, MacroAuthorizationServiceImpl, MacroAuthorizationState,
};
use macro_env_var::env_var;
use macro_sha_count_client::Redis;
use models_properties::service::property_change_source::PropertyChangeSource;
use models_properties::service::property_value::PropertyValue;
use notification::domain::service::SqsNotificationIngress;
use notification::outbound::queue::SqsQueue;
use opensearch_client::OpensearchClient;
use projects_hex::{
    domain::service::ProjectServiceImpl,
    inbound::axum_router::ProjectRouterState,
    outbound::{
        DynamoBulkUploadAdapter, PgProjectRepo, S3ProjectUploadAdapter, ShaCountAdapter,
        SqsProjectSearchIndexer,
    },
};
use properties::{
    NotificationServiceImpl, PermissionServiceImpl, PropertiesPgRepo, PropertiesServiceImpl,
    inbound::axum_router::PropertiesRouterState,
};
use readonly_pool::ReadOnlyPool;
use reminders::{
    inbound::axum_router::RemindersRouterState, outbound::pg_reminders_repo::PgRemindersRepo,
};
use search_service::SearchHandlerState;
use soup::{
    domain::service::SoupImpl, inbound::axum_router::SoupRouterState,
    outbound::pg_soup_repo::PgSoupRepo,
};
use soup_realtime::{
    domain::service::SoupRealtimeConsumerService, outbound::soup_consumer::SoupTopicConsumer,
};
use sqlx::PgPool;
use std::sync::Arc;
use sync_service_client::SyncServiceClient;
use system_properties::{
    PgSystemPropertiesRepository, StatusOption, SystemPropertiesService as _,
    SystemPropertiesServiceImpl, SystemPropertyKey,
};
use tokio_util::task::TaskTracker;
use webhook::{
    domain::service::WebhookServiceImpl,
    domain::stream::WebhookEventStreamServiceImpl,
    inbound::axum_router::WebhookRouterState as MacroWebhookRouterState,
    inbound::stream_router::WebhookStreamRouterState,
    outbound::{
        http_validator::ReqwestWebhookValidationClient,
        pg_repository::PgRepository as PgWebhookRepo,
    },
};

/// Event broker shared by DSS services.
pub(crate) type DssEventBroker = MacroEventBrokerService<KafkaEventPublisher, TaskTracker>;

/// The notification service behind the GraphQL mutations that change a
/// notification's state. Unlike [`ai_tools::ToolNotificationService`], it
/// publishes each change, so the viewer's other sessions and the server's
/// own live feeds and unread counts hear a read or a done made here.
pub(crate) type GraphqlNotificationWriter =
    notification::domain::service::NotificationReaderService<
        notification::outbound::repository::DbNotificationRepository<sqlx::PgPool>,
        ai_tools::ToolNotificationQueue,
        ai_tools::NoOpSnsEndpointManager,
        notification::outbound::kafka_notification_realtime::KafkaNotificationRealtimePublisher<
            DssEventBroker,
        >,
    >;

/// CRM service for DSS — no-op resolver since DSS doesn't populate.
pub(crate) type DssCrmService = crm::domain::service::CrmServiceImpl<
    crm::outbound::companies_repo::CompaniesRepositoryImpl,
    crm::outbound::no_op_resolver::NoOpCompanyMetadataResolver,
>;

pub(crate) type DssEmailService = EmailServiceImpl<
    EmailPgRepo,
    FrecencyQueryServiceImpl<FrecencyPgStorage>,
    sqs_client::SQS,
    DssCrmService,
    EntityAccessManagementService,
    DssEventBroker,
>;

/// CRM router state.
pub(crate) type DssCrmStageService = crm::domain::stages::CrmStageServiceImpl<
    crm::outbound::companies_repo::CompaniesRepositoryImpl,
    crm::outbound::stage_definitions::PropertiesStageDefinitionStore<PropertiesService>,
>;

pub(crate) type DssPipelineService = crm::domain::pipelines::PipelineServiceImpl<
    crm::outbound::pipelines::PgPipelineRepo<
        databases::outbound::pg_cell_store::PgCellStore<PropertiesPgRepo>,
    >,
    DatabasesServiceType,
    EntityAccessService,
    crm::outbound::stage_definitions::PropertiesStageDefinitionStore<PropertiesService>,
>;
pub(crate) type DssPipelineState = crm::inbound::pipelines::PipelineRouterState<
    DssPipelineService,
    EntityAccessService,
    AuthorizationService,
>;

pub(crate) type DssPipelineWorkflowState =
    crm::inbound::pipeline_workflows::PipelineWorkflowRouterState<
        ai_tools::ToolPipelineWorkflows,
        ai_tools::ToolCrmTransferService,
        AuthorizationService,
    >;

/// Merging duplicate CRM records, across every owner of rows that name them.
pub(crate) type DssMergeService = crm::domain::record_merge::service::RecordMergeService<
    crm::outbound::record_merge::PgRecordMergeRepository<DatabasesServiceType>,
>;
pub(crate) type DssMergeState = crm::inbound::record_merge::MergeRouterState<
    DssMergeService,
    EntityAccessService,
    AuthorizationService,
>;

pub(crate) type DssCrmState = crm::inbound::axum_router::CrmRouterState<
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
    call::domain::service::CallRecordQueryServiceImpl<call::outbound::pg_call_repo::PgCallRepo>,
    DssCrmService,
    GithubPullRequestServiceType,
>;

type DssSoupState =
    SoupRouterState<DssSoupService, DssEmailService, EntityAccessService, AuthorizationService>;

/// Realtime Soup consumer service used by GraphQL subscriptions.
pub(crate) type DssSoupRealtimeService = SoupRealtimeConsumerService<SoupTopicConsumer>;

/// Realtime notification consumer service used by GraphQL subscriptions.
pub(crate) type DssNotificationRealtimeService =
    notification::domain::service::WebSocketNotificationConsumerService<
        notification::outbound::notification_consumer::NotificationTopicConsumer<
            model_notifications::NotifEvent,
        >,
        model_notifications::NotifEvent,
    >;

/// Realtime activity consumer service used by GraphQL subscriptions.
pub(crate) type DssActivityRealtimeService =
    activity::ActivityRealtimeConsumerService<activity::ActivityTopicConsumer>;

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
    Arc<ai_tools::ToolNotificationService>,
    complete_graph::PropertiesEntityPropertyReader<PropertiesService, EntityAccessService>,
    complete_graph::EmailServiceEmailContentReader<DssEmailService, EntityAccessService>,
    Arc<FavoritesServiceType>,
    Arc<EntityAccessService>,
    DssActivityReader,
>;

/// GraphQL activity reader over the Postgres activity log (readonly pool).
pub(crate) type DssActivityReader = complete_graph::ActivityPortReader<
    activity::domain::visible_reads::VisibleActivityReads<
        activity::outbound::pg_activity_repo::PgActivityRepo,
        activity::outbound::entity_access_audience::EntityAccessActivityAudience<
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

/// Type alias for the entity access service.
pub(crate) type EntityAccessService = EntityAccessServiceImpl<PgAccessRepository>;

/// Calendar occurrence query service.
pub(crate) type DssCalendarService = CalendarService<PgCalendarRepository>;

/// Calendar occurrence router state.
pub(crate) type DssCalendarState = CalendarRouterState<DssCalendarService, AuthorizationService>;

/// Service for asking to join calendar events shared with a channel.
pub(crate) type DssCalendarJoinRequestService =
    calendar_events::domain::join_requests::CalendarJoinRequestServiceImpl<
        PgCalendarRepository,
        calendar_events::outbound::notification_notifier::NotificationCalendarJoinRequestNotifier<
            NotificationIngressType,
        >,
        calendar_events::outbound::gateway_refresh::GatewayCalendarRefresh,
    >;

/// Calendar join-request router state.
pub(crate) type DssCalendarJoinRequestState =
    calendar_events::inbound::join_request_router::CalendarJoinRequestRouterState<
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
        use properties::PropertiesService as _;

        let status_option = StatusOption::try_from(status).map_err(|e| anyhow::anyhow!(e))?;
        let current = self
            .properties
            .get_system_property_value(
                &access.clone().try_into_requirement::<ViewAccessLevel>()?,
                SystemPropertyKey::Status,
            )
            .await?;
        // PR edits and comments re-send In Review; an unchanged status publishes nothing.
        if current == Some(PropertyValue::SelectOption(vec![status_option.uuid()])) {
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
                Some(
                    models_properties::api::requests::SetPropertyValue::SelectOption {
                        option_id: status_option.uuid(),
                    },
                ),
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
        value: Option<models_properties::api::requests::SetPropertyValue>,
    ) -> anyhow::Result<()> {
        use properties::PropertiesService as _;

        let entity_access_receipt =
            task_property_edit_receipt(self.entity_access_service.as_ref(), principal, entity_id)
                .await?;
        self.properties
            .set_entity_property(&entity_access_receipt, property_definition_id, value)
            .await
            .map(|_| ())
            .map_err(Into::into)
    }

    async fn copy_task_properties(
        &self,
        from_task_id: &str,
        to_task_id: &str,
    ) -> anyhow::Result<()> {
        use system_properties::SystemPropertiesService as _;

        self.system_properties
            .copy_task_properties(from_task_id, to_task_id)
            .await
            .map_err(Into::into)
    }
}

pub(crate) type EntityAccessManagementService =
    entity_access_management::domain::service::EntityAccessManagementServiceImpl<
        entity_access_management::outbound::PgRepository,
    >;

pub(crate) type DocumentService = DocumentServiceImpl<
    PgDocumentRepo<PgBotsRepo>,
    S3UploadUrlAdapter,
    TaskPropertiesAdapter,
    ConnectionServiceImpl<EntityAccessService, ConnectionGatewayImpl>,
    EntityAccessManagementService,
    ForeignEntityServiceImpl<PgForeignEntityRepo>,
    DssEventBroker,
    sync_service_client::SyncServiceClient,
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
    access_requests::inbound::axum_router::AccessRequestsRouterState<
        access_requests::outbound::postgres::PgRequestRepository,
        EntityAccessService,
        access_requests::domain::ports::SystemClock,
        AuthorizationService,
    >;

/// Type alias for the documents router state.
pub(crate) type DocumentsState =
    DocumentRouterState<DocumentService, EntityAccessService, AuthorizationService>;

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
                    ai_tools::ToolNotificationService,
                    notification::outbound::withdrawal::PgNotificationWithdrawal,
                >,
            >,
            ContactsChannelDispatcher<
                ListWritesGate<SqsContactsIngress<SqsContactsQueue>, PostHogFeatureFlags>,
            >,
            DssEventBroker,
        >,
    >,
    PgChannelReferenceSharePermissions<EntityAccessService>,
    channels::outbound::static_file_pictures::StaticFileChannelPictures,
>;

/// Type alias for the channels router state.
pub(crate) type DssChannelsState =
    ChannelsRouterState<DssChannelService, EntityAccessService, AuthorizationService>;

/// Type alias for the bots service wired into DSS.
pub(crate) type DssBotService = BotServiceImpl<
    PgBotsRepo,
    DssEventBroker,
    DssHarnessService,
    ai_tools::ConnectorsAppCatalog<connectors::Connectors>,
>;

/// Type alias for the bots router state.
pub(crate) type DssBotsState =
    BotsRouterState<DssBotService, EntityAccessService, AuthorizationService>;

/// Type alias for the harnesses service wired into DSS.
pub(crate) type DssHarnessService = harnesses::domain::service::HarnessServiceImpl<
    harnesses::outbound::pg_harness_repo::PgHarnessRepo,
    hosted_runtimes::outbound::pg::PgComputerAgents,
>;

/// Type alias for the harnesses router state.
pub(crate) type DssHarnessesState =
    harnesses::inbound::axum_router::HarnessesRouterState<DssHarnessService, AuthorizationService>;

/// Type alias for the channel bot webhook router state.
pub(crate) type DssChannelBotWebhookState =
    ChannelBotWebhookRouterState<DssBotService, EntityAccessService, AuthorizationService>;

/// Shared messages use the same parent access and authentication services as DSS.
pub(crate) type DssMessagesState =
    messages::inbound::axum_router::MessagesRouterState<EntityAccessService, AuthorizationService>;

/// Document discussion delivery shared by the message service and PDF annotation edits.
pub(crate) type DssDiscussionDelivery = messages::domain::delivery::DiscussionDelivery<
    messages::outbound::pg_discussion_context::ParentDiscussionContext<
        initiative::domain::lookup::InitiativeLookup<initiative::outbound::PgInitiativeRepo>,
        PropertiesService,
    >,
    messages::outbound::entity_access_audience::EntityAccessMessageAudience<EntityAccessService>,
    messages::outbound::connection_gateway::ConnectionGatewayMessages,
    messages::outbound::notification_sender::MessageNotificationSender<NotificationIngressType>,
    messages::outbound::pg_discussion_context::PgDiscussionContext,
>;

/// PDF annotation geometry edits and deletes authorized through document access.
pub(crate) type DssAnnotationService = messages::domain::annotations::AnnotationService<
    macro_db_client::annotations::repository::PgAnnotationRepository,
    EntityAccessService,
    DssDiscussionDelivery,
>;

/// Type alias for the call connection service.
pub(crate) type CallConnectionService =
    ConnectionServiceImpl<EntityAccessService, ConnectionGatewayImpl>;

/// Type alias for the VoIP push sender (optional at runtime via `Option`).
pub(crate) type DssVoipPushSender = Option<
    notification::domain::service::VoipPushServiceImpl<
        notification::outbound::repository::DbNotificationRepository<sqlx::PgPool>,
        notification::outbound::mobile::MobilePushAdapter<aws_sdk_sns::Client>,
    >,
>;

/// Type alias for the call service.
pub(crate) type DssCallService = CallServiceImpl<
    PgCallRepo,
    LivekitRtcClient,
    CallConnectionService,
    EntityAccessService,
    NotificationIngressType,
    Option<call::outbound::s3_recording_storage::S3RecordingStorage>,
    call::outbound::ai_call_summarizer::AiCallSummarizer,
    DssVoipPushSender,
    call::outbound::pg_voice_repo::PgVoiceRepo,
    DssEventBroker,
>;

/// Type alias for the call router state.
pub(crate) type DssCallState =
    CallRouterState<DssCallService, EntityAccessService, AuthorizationService>;

/// Type alias for the call webhook router state.
pub(crate) type DssCallWebhookState = WebhookRouterState<DssCallService>;

/// Type alias for the internal call router state.
pub(crate) type DssCallInternalState = InternalCallRouterState<DssCallService>;

/// Chat service used by the unified entity mutation adapter.
pub(crate) type DssChatMutationService = chat::domain::service::ChatServiceImpl<
    chat::outbound::postgres::PgChatRepo<PgBotsRepo>,
    (),
    EntityAccessManagementService,
>;

/// Chat service for owner-checked permanent deletes. Unlike
/// [`DssChatMutationService`] it publishes chat events, which is how search
/// and activity learn a chat is gone.
pub(crate) type DssChatPurgeService = chat::domain::service::ChatServiceImpl<
    chat::outbound::postgres::PgChatRepo<PgBotsRepo>,
    (),
    EntityAccessManagementService,
    DssEventBroker,
>;

/// State of `DELETE /internal/owned/{entity_type}/{entity_id}`.
pub(crate) type DssOwnedPurgeState =
    super::internal::OwnedPurgeState<DssDocumentPurger, DssChatPurgeService, ProjectService>;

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
pub(crate) type TimeTrackingServiceType = time_tracking::domain::service::TimeTrackingServiceImpl<
    time_tracking::outbound::pg_time_repo::PgTimeTrackingRepository,
    EntityAccessService,
    time_tracking::outbound::kafka_events::BrokerTimeEntryEventPublisher<DssEventBroker>,
    time_tracking::outbound::gateway_updates::GatewayTimeTrackingUpdates,
>;

/// Type alias for the time tracking router state.
pub(crate) type DssTimeTrackingState = time_tracking::inbound::axum_router::TimeTrackingRouterState<
    TimeTrackingServiceType,
    EntityAccessService,
    AuthorizationService,
>;

/// Type alias for the time report service.
pub(crate) type TimeReportServiceType =
    time_tracking::domain::report_service::TimeReportServiceImpl<
        time_tracking::outbound::pg_report_repo::PgTimeReportRepository,
        EntityAccessService,
        time_tracking::outbound::project_tasks::SystemPropertyProjectTasks<
            system_properties::SystemPropertiesServiceImpl<
                system_properties::PgSystemPropertiesRepository,
            >,
        >,
    >;

/// Type alias for the time report router state.
pub(crate) type DssTimeReportState = time_tracking::inbound::report_router::TimeReportRouterState<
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
>;

/// Type alias for the account manager router state.
pub(crate) type DssAccountManagerState =
    AccountManagerRouterState<AccountManagerServiceType, AuthorizationService>;

/// Type alias for the user API key service.
pub(crate) type UserApiKeyServiceType = UserApiKeyServiceImpl<PgUserApiKeysRepo>;

/// Type alias for the user API key router state.
pub(crate) type DssUserApiKeyState =
    UserApiKeyRouterState<UserApiKeyServiceType, AuthorizationService>;

/// Type alias for the databases service.
pub(crate) type DatabasesServiceType =
    PgDatabasesService<GatewayTableEventPublisher, DssEventBroker, EntityAccessService>;

/// HTTP SQL queries over the same database, access and Soup services.
pub(crate) type DssSqlState = databases_sql::inbound::axum_router::SqlRouterState<
    DatabasesServiceType,
    EntityAccessService,
    DssSoupService,
    DssContactReads,
    AuthorizationService,
>;

/// Contact reads that follow each viewer's `contacts-list-reads` flag between
/// the legacy graph and the list-aware tables.
pub(crate) type DssContactReads = contacts::domain::list_reads::FlaggedContactReads<
    contacts::domain::service::ContactsDomainService<
        contacts::outbound::repository::DbContactsRepository,
        Option<contacts::outbound::gateway::ConnectionGatewayNotifier>,
    >,
    contacts::outbound::repository::DbContactsRepository,
    feature_flags::outbound::posthog::PostHogFeatureFlags,
>;

/// Type alias for the databases router state.
pub(crate) type DssDatabasesState =
    DatabasesRouterState<DatabasesServiceType, EntityAccessService, AuthorizationService>;

/// Webhooks insert rows through the databases domain service, so they keep its validation and events.
pub(crate) type DatabaseWebhooksServiceType =
    database_webhooks::wiring::PgDatabaseWebhooksService<DatabasesServiceType, EntityAccessService>;

/// Webhooks use the same authentication and entity-access services as databases.
pub(crate) type DssDatabaseWebhooksState =
    database_webhooks::inbound::axum_router::DatabaseWebhooksRouterState<
        DatabaseWebhooksServiceType,
        EntityAccessService,
        AuthorizationService,
    >;

/// Forms compose the databases domain service, so row writes retain its validation and events.
pub(crate) type FormsServiceType = forms::wiring::PgFormsService<
    DatabasesServiceType,
    EntityAccessService,
    forms::outbound::gateway_event_publisher::GatewayFormEventPublisher,
    DssEventBroker,
    CollabSurfaceServiceType,
>;

/// Artifacts: versions and records in Postgres, files in the document
/// bucket, documents through the documents domain, their own databases
/// through the databases service, rolled out by `enable-artifacts`.
pub(crate) type ArtifactServiceType = artifacts::domain::service::ArtifactService<
    artifacts::outbound::pg_versions::PgArtifactVersions,
    artifacts::outbound::s3_objects::S3ArtifactObjects,
    crate::outbound::artifacts::DssArtifactDocuments,
    artifacts::outbound::flagged_rollout::FlaggedArtifacts<PostHogFeatureFlags>,
    artifacts::outbound::pg_records::PgArtifactRecords,
    artifacts::outbound::service_databases::ServiceDatabases<DatabasesServiceType>,
    (
        (Arc<SharedReadsServiceType>, Arc<RefreshServiceType>),
        Arc<PreviewServiceType>,
    ),
>;

/// Artifact previews: the queue and newest version in Postgres, images in
/// S3, rendered by the AI editing worker's headless browser as the owner,
/// with a read credential from the authentication service.
pub(crate) type PreviewServiceType = artifacts::domain::preview::service::PreviewService<
    artifacts::outbound::pg_records::PgArtifactRecords,
    artifacts::outbound::s3_objects::S3ArtifactObjects,
    crate::outbound::artifact_previews::WorkerPreviewRenderer,
    artifacts::domain::preview::ports::DocumentSubjects<
        crate::outbound::artifacts::DssArtifactDocuments,
        artifacts::outbound::pg_versions::PgArtifactVersions,
    >,
    crate::outbound::artifacts::AuthServiceCredentialIssuer,
>;

/// The `/artifacts/{id}/preview` route's state.
pub(crate) type DssPreviewState = artifacts::inbound::preview_router::PreviewRouterState<
    PreviewServiceType,
    crate::outbound::artifacts::DssArtifactDocuments,
    EntityAccessService,
    AuthorizationService,
>;

/// The team gallery: listings in Postgres, team shares through the
/// documents domain.
pub(crate) type GalleryServiceType = artifacts::domain::gallery::service::GalleryService<
    artifacts::outbound::pg_records::PgArtifactRecords,
    crate::outbound::artifacts::DssArtifactDocuments,
>;

/// The `/artifacts/gallery` and `/artifacts/{id}/gallery` routes' state.
pub(crate) type DssGalleryState = artifacts::inbound::gallery_router::GalleryRouterState<
    GalleryServiceType,
    crate::outbound::artifacts::DssArtifactDocuments,
    EntityAccessService,
    AuthorizationService,
>;

/// Refreshes: routine grants in Postgres, routines read and run through the
/// scheduled-action service as their owner, owners told as for shared reads.
pub(crate) type RefreshServiceType = artifacts::domain::refresh::service::RefreshService<
    artifacts::outbound::pg_routine_grants::PgRoutineGrants,
    artifacts::outbound::pg_versions::PgArtifactVersions,
    crate::outbound::artifacts::DssArtifactDocuments,
    crate::outbound::artifact_refresh::DssOwnerRoutines,
    crate::outbound::artifact_shared_reads::DssSharedReadPeople,
    crate::outbound::artifact_shared_reads::DssSharedReadNotices,
>;

/// The `/artifacts/{id}/refresh` routes' state.
pub(crate) type DssRefreshState = artifacts::inbound::refresh_router::RefreshRouterState<
    RefreshServiceType,
    crate::outbound::artifacts::DssArtifactDocuments,
    EntityAccessService,
    AuthorizationService,
>;

/// Shared reads: grants and answers in Postgres, saved queries run through
/// the SQL service, owners told through the notification ingress.
pub(crate) type SharedReadsServiceType =
    artifacts::domain::shared_reads::service::SharedReadsService<
        artifacts::outbound::pg_shared_reads::PgSharedReads,
        artifacts::outbound::pg_versions::PgArtifactVersions,
        crate::outbound::artifacts::DssArtifactDocuments,
        crate::outbound::artifact_shared_reads::DssSharedQueries,
        crate::outbound::artifact_shared_reads::DssSharedReadPeople,
        crate::outbound::artifact_shared_reads::DssSharedReadNotices,
        artifacts::outbound::pg_records::PgArtifactRecords,
    >;

/// The `/artifacts/{id}/shared` routes' state.
pub(crate) type DssSharedReadsState =
    artifacts::inbound::shared_reads_router::SharedReadsRouterState<
        SharedReadsServiceType,
        crate::outbound::artifacts::DssArtifactDocuments,
        EntityAccessService,
        AuthorizationService,
    >;

/// The `/artifacts` routes' state; public links share the public call
/// routes' Redis limiter.
pub(crate) type DssArtifactsState = artifacts::inbound::axum_router::ArtifactsRouterState<
    ArtifactServiceType,
    crate::outbound::artifacts::DssArtifactDocuments,
    EntityAccessService,
    AuthorizationService,
    DssWebhookRateLimiter,
>;

/// Home widgets: stored in Postgres, shown while entity access lets the
/// person open their item.
pub(crate) type HomeWidgetsServiceType = home_widgets::domain::service::HomeWidgetsService<
    home_widgets::outbound::pg_home_widgets::PgHomeWidgets,
    home_widgets::outbound::entity_widget_access::EntityWidgetAccess<EntityAccessService>,
>;

/// The Home widget routes' state.
pub(crate) type DssHomeWidgetsState = home_widgets::inbound::axum_router::HomeWidgetsRouterState<
    HomeWidgetsServiceType,
    EntityAccessService,
    AuthorizationService,
>;

/// The artifact runtime: page credentials from the authentication service,
/// limited per artifact and viewer in Redis; consents and rail pins in
/// Postgres.
pub(crate) type ArtifactRuntimeServiceType =
    artifacts::domain::runtime_service::ArtifactRuntimeService<
        crate::outbound::artifacts::AuthServiceCredentialIssuer,
        artifacts::outbound::credential_limiter::TokenBucketCredentialLimiter<
            rate_limit::RedisRateLimitAdapter<redis::aio::ConnectionManager>,
        >,
        artifacts::outbound::pg_runtime::PgViewerConsents,
        artifacts::outbound::pg_runtime::PgRailPins,
        crate::outbound::artifacts::DssArtifactAccess,
    >;

/// The artifact runtime routes' state.
pub(crate) type DssArtifactRuntimeState = artifacts::inbound::runtime_router::RuntimeRouterState<
    ArtifactRuntimeServiceType,
    crate::outbound::artifacts::DssArtifactDocuments,
    EntityAccessService,
    AuthorizationService,
>;

/// Forms use the same authentication and entity-access services as databases.
pub(crate) type DssFormsState = forms::inbound::axum_router::FormsRouterState<
    FormsServiceType,
    EntityAccessService,
    AuthorizationService,
>;

/// Database onboarding composes transaction-capable owning domain adapters.
pub(crate) type DssDatabaseStarterState =
    databases::inbound::starter_router::DatabaseStarterRouterState<
        databases::domain::starter::DatabaseStarterServiceImpl<
            databases::outbound::pg_starter::PgDatabaseStarterRepo<
                properties::outbound::properties_pg_repo::PropertiesPgRepo,
            >,
            DssEventBroker,
        >,
        AuthorizationService,
    >;

/// HTTP-only authorization adapter: revalidates notification recipients. DSS
/// never authorizes worker targets; that capability fails closed here.
pub(crate) struct SlackAdminAuthorizer(
    pub Arc<EntityAccessService>,
    pub entity_access::outbound::PgAccessRepository,
);

impl slack_integration::domain::ports::ImportProgressAccess for SlackAdminAuthorizer {
    async fn participating_targets(
        &self,
        viewer: &macro_user_id::user_id::MacroUserIdStr<'_>,
        targets: &[uuid::Uuid],
    ) -> slack_integration::domain::ports::PortResult<Vec<uuid::Uuid>> {
        use entity_access::domain::ports::AccessRepository as _;
        self.1
            .check_user_channel_membership(Some(&viewer.0), targets)
            .await
            .map_err(|error| {
                rootcause::Report::new(error)
                    .context(slack_integration::domain::models::ImportError::Retryable)
            })
    }
}

impl slack_integration::domain::ports::ImportAuthorizer for SlackAdminAuthorizer {
    async fn require_admin(
        &self,
        team: slack_integration::domain::models::TeamId,
        user: &macro_user_id::user_id::MacroUserIdStr<'_>,
    ) -> slack_integration::domain::ports::PortResult<()> {
        use entity_access::domain::{
            models::{AdminTeamRole, EntityType},
            ports::EntityAccessService as _,
        };
        self.0
            .generate_entity_access_receipt::<AdminTeamRole>(
                &user.0,
                None,
                &team.to_string(),
                EntityType::Team,
            )
            .await
            .map_err(|_| slack_integration::domain::models::ImportError::AdminRequired)?;
        Ok(())
    }

    async fn require_target(
        &self,
        _: slack_integration::domain::models::TeamId,
        _: &macro_user_id::user_id::MacroUserIdStr<'_>,
        _: &slack_integration::domain::models::ConversationMetadata,
        _: uuid::Uuid,
    ) -> slack_integration::domain::ports::PortResult<()> {
        Err(slack_integration::domain::models::ImportError::Unavailable.into())
    }
}

pub(crate) type SlackService = slack_integration::domain::service::SlackImportService<
    slack_integration::outbound::pg_slack_import_repo::PgSlackImportRepo,
    slack_integration::outbound::s3_storage::S3ImportStorage,
    slack_integration::outbound::import_ledger::CanonicalImportLedger<
        import::outbound::pg_import_repo::PgImportRepo,
    >,
    slack_integration::outbound::gateway_notifier::GatewayImportNotifier,
    SlackAdminAuthorizer,
    Box<dyn Fn(slack_integration::domain::models::TeamId) -> bool + Send + Sync>,
>;

pub(crate) type DssSlackState = slack_integration::inbound::axum_router::SlackRouterState<
    SlackService,
    EntityAccessService,
    AuthorizationService,
>;

/// Type alias for the reminders service.
pub(crate) type RemindersServiceType =
    reminders::domain::email_followup::reminder_service::EmailRemindersService<
        PgRemindersRepo,
        DssEmailService,
        reminders::domain::ports::SystemClock,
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
    initiative::inbound::axum_router::InitiativeActivityRouterState<
        activity::outbound::pg_activity_repo::PgActivityRepo,
        EntityAccessService,
        AuthorizationService,
    >;

/// Type alias for the collab-surface service.
pub(crate) type CollabSurfaceServiceType = collab_surface::outbound::PgCollabSurfaceService<
    forms::outbound::collaborative_layout::RepositoryFormIds<
        forms::outbound::pg_forms_repo::PgFormsRepo,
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
pub(crate) type DssWebhookRateLimiter =
    rate_limit::RateLimitServiceImpl<rate_limit::RedisRateLimitAdapter<redis::Client>>;

/// Type alias for the product webhook router state.
pub(crate) type DssWebhookState =
    MacroWebhookRouterState<DssWebhookService, DssWebhookRateLimiter, AuthorizationService>;

/// Type alias for the service backing the webhook-event SSE endpoint.
pub(crate) type DssSseStreamService = WebhookEventStreamServiceImpl<
    EntityAccessService,
    PgWebhookRepo,
    crate::outbound::stream_contacts::ContactsStreamChecker<DssContactReads>,
    crate::outbound::stream_team_agents::TeamAgentStreamChecker<
        team_agents::outbound::pg_team_agents_repo::PgTeamAgentsRepo,
    >,
>;

/// Type alias for the webhook-event SSE router state.
pub(crate) type DssSseStreamState =
    WebhookStreamRouterState<DssSseStreamService, AuthorizationService>;

/// Type alias for the dictation router state; shares the webhook Redis limiter.
pub(crate) type DssDictationState = dictation::inbound::axum_router::DictationRouterState<
    dictation::domain::DictationServiceImpl<
        dictation::outbound::WhisperTranscriber,
        dictation::outbound::SymphoniaRecordingInspector,
    >,
    DssWebhookRateLimiter,
    AuthorizationService,
>;

#[derive(Clone, FromRef)]
pub(crate) struct ApiContext {
    pub search_term_matching: Arc<dyn search_service::TermMatchingRollout>,
    /// Each caller's unified search lane, shared by both search mounts.
    pub search_lanes: Arc<search_service::SearchLanes>,
    /// The search allowance each account's user API keys share, in Redis.
    pub api_key_search_buckets: Arc<dyn search_service::SearchTokenBuckets>,
    /// The people a name typed after a search operator names, by the same
    /// per-viewer directory reads as `contactsNamedBy`.
    pub search_people_names: Arc<dyn search_service::SearchPeopleNames>,
    pub passwords_state: passwords::inbound::router::PasswordRouterState<AuthorizationService>,
    pub passwords_agent_state:
        passwords::inbound::agent_router::AgentRouterState<AuthorizationService>,
    pub dictation_state: DssDictationState,
    pub db: PgPool,
    pub readonly_db: ReadOnlyPool,
    pub redis_client: Arc<Redis>,
    pub s3_client: Arc<S3>,
    pub github_sync_service: Arc<GithubSyncServiceType>,
    pub github_pull_request_index_state: DssGithubPullRequestIndexState,
    pub github_pull_request_state: DssGithubPullRequestState,
    pub github_pull_request_changes_state: DssGithubPullRequestChangesState,
    pub dynamodb_client: Arc<DynamodbClient>,
    pub dynamo_db: aws_sdk_dynamodb::Client,
    pub soup_router_state: DssSoupState,
    pub graphql_soup_schema: DssGraphqlSoupSchema,
    pub agent_session_log_subscriptions: complete_graph::AgentSessionLogSubscriptions,
    pub agent_session_activity_subscriptions: complete_graph::AgentSessionActivitySubscriptions,
    pub graphql_notification_reader: Arc<ai_tools::ToolNotificationService>,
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
    pub initiative_activity_state: DssInitiativeActivityState,
    pub graphql_crm_context: graphql_crm::CrmGraphqlContext,
    pub graphql_crm_mutation_context: graphql_crm::CrmMutationContext,
    pub graphql_initiative_context: graphql_initiative::InitiativeGraphqlContext,
    pub graphql_time_tracking_context: graphql_time_tracking::TimeTrackingGraphqlContext,
    pub graphql_time_report_context: graphql_time_tracking::TimeReportGraphqlContext,
    pub graphql_database_rows_context: graphql_databases::DatabaseRowsGraphqlContext,
    /// The databases service's reads of the rows that reference a project.
    pub graphql_database_references_context: graphql_databases::DatabaseReferencesGraphqlContext,
    pub graphql_scheduled_action_context: graphql_scheduled_action::ScheduledActionGraphqlContext,
    pub graphql_contacts_context: graphql_contacts::ContactsGraphqlContext,
    pub graphql_calendar_context: graphql_calendar::CalendarGraphqlContext,
    pub graphql_calendar_mutation_context: graphql_calendar::CalendarGraphqlMutationContext,
    pub graphql_work_feed_context: complete_graph::WorkFeedGraphqlContext,
    pub graphql_registered_work_context: complete_graph::RegisteredWorkGraphqlContext,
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
    pub artifact_runtime_state: DssArtifactRuntimeState,
    pub home_widgets_state: DssHomeWidgetsState,
    pub shared_reads_state: DssSharedReadsState,
    /// The `/artifacts/{id}/refresh` routes.
    pub refresh_state: DssRefreshState,
    pub gallery_state: DssGalleryState,
    /// The `/artifacts/{id}/preview` route.
    pub preview_state: DssPreviewState,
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
    pub sync_sessions: sync_router::session::SyncSessionFactory,
    pub system_properties_service: Arc<SystemPropertiesService>,
    pub properties_service: Arc<PropertiesService>,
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
    pub guest_chat_service: Arc<dyn messages::domain::service::guest_chat::GuestChatApi>,
    pub annotation_service: Arc<DssAnnotationService>,
    /// Shared channel service, for calling channel domain operations outside
    /// the channels router (starter-doc seeding records mention backlinks).
    pub channel_service: Arc<DssChannelService>,
    pub bots_state: DssBotsState,
    pub harnesses_state: DssHarnessesState,
    pub channel_bot_webhook_state: DssChannelBotWebhookState,
    pub call_state: DssCallState,
    pub call_webhook_state: DssCallWebhookState,
    pub call_public_rate_limiter: DssWebhookRateLimiter,
    /// Redis counters behind each user's streamed sync budget, over one
    /// shared connection: every stream page charges it.
    pub sync_stream_budget: rate_limit::RedisRateLimitAdapter<redis::aio::ConnectionManager>,
    /// The operator's switch that turns the streamed sync off.
    pub sync_stream_switch: std::sync::Arc<
        crate::api::graphql_soup::stream::switch::SyncStreamSwitch<PostHogFeatureFlags>,
    >,
    pub webhook_state: DssWebhookState,
    pub sse_stream_state: DssSseStreamState,
    pub call_internal_state: DssCallInternalState,
    pub cal_webhook_state: DssCalWebhookState,
    pub entity_access_management_service: EntityAccessManagementService,
    pub crm_state: DssCrmState,
    pub owned_purge_state: DssOwnedPurgeState,
    pub pipeline_state: DssPipelineState,
    pub pipeline_workflow_state: DssPipelineWorkflowState,
    pub merge_state: DssMergeState,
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

/// Team property definitions another feature manages from its own settings,
/// which the generic property writes (REST and GraphQL) refuse.
pub(crate) fn managed_team_property_definitions() -> [String; 1] {
    [crm::domain::stages::CRM_TEAM_STAGE_DEFINITION_NAME.to_string()]
}

impl FromRef<ApiContext> for PropertiesHandlerState {
    fn from_ref(ctx: &ApiContext) -> Self {
        PropertiesHandlerState::from(ctx)
    }
}

impl From<&ApiContext> for SearchHandlerState {
    fn from(ctx: &ApiContext) -> Self {
        SearchHandlerState {
            db: ctx.readonly_db.clone(),
            crm_db: ctx.db.clone(),
            opensearch_client: ctx.opensearch_client.clone(),
            entity_access_service: ctx.entity_access_service.clone(),
            authorization_state: ctx.authorization_state.clone(),
            agent_session_search_metadata: Arc::new(AgentSessionSearchMetadataServiceImpl::new(
                PgAgentSessionRepo::new(
                    ctx.db.clone(),
                    OwnedEntityRegistrar::new(OwnerGrantPolicy::new(PgBotsRepo::new(
                        ctx.db.clone(),
                    ))),
                ),
            ))
                as Arc<dyn AgentSessionSearchMetadataService>,
            calendar_search_enabled: ctx.config.calendar_search_enabled,
            calendar_event_labels: Arc::new(CalendarService::new(PgCalendarRepository::new(
                ctx.readonly_db.0.clone(),
            ))) as Arc<dyn CalendarEventLabelReader>,
            term_matching_rollout: ctx.search_term_matching.clone(),
            search_lanes: ctx.search_lanes.clone(),
            api_key_search_buckets: ctx.api_key_search_buckets.clone(),
            people_names: ctx.search_people_names.clone(),
        }
    }
}

impl FromRef<ApiContext> for crate::api::saved_views::definitions::SavedViewDefinitionsState {
    fn from_ref(ctx: &ApiContext) -> Self {
        Self(ctx.saved_views.clone())
    }
}

impl FromRef<ApiContext> for SearchHandlerState {
    fn from_ref(ctx: &ApiContext) -> Self {
        SearchHandlerState::from(ctx)
    }
}

/// `#[derive(FromRef)]` only exposes direct field types, so hand the email
/// router state out of the nested soup router state for email-link extractors
/// that key off `EmailRouterState`.
impl FromRef<ApiContext>
    for email::inbound::axum::previews_router::EmailRouterState<DssEmailService>
{
    fn from_ref(ctx: &ApiContext) -> Self {
        FromRef::from_ref(&ctx.soup_router_state)
    }
}
