use crate::cognition::config::Config;
use crate::cognition::service::ai_stream_registry::AiStreamRegistry;
use agent_tools::{
    AiToolSet, ToolCallToolContext, ToolDocumentService, ToolDocumentToolContext, ToolEmailService,
    ToolEmailToolContext, ToolEntityAccessService, ToolPropertiesToolContext, ToolServiceContext,
    ToolSoupService,
};
use ai_chat_core::service::MessageServiceImpl;
use ai_chat_inbound::attachment::ChatAttachmentService;
use ai_chat_outbound::postgres::PgChatRepo;
use attachment::provider::AttachmentProvider;
use axum::extract::FromRef;
use bots_outbound::pg_bots_repo::PgBotsRepo;
use channels_inbound::attachment::ChannelAttachmentService;
use channels_outbound::pg_channels_repo::PgChannelsRepo;
use connection_gateway::service::connection::ConnectionRepo;
use connection_gateway_client::ConnectionGatewayClient;
use document_storage_service_client::DocumentStorageServiceClient;
use documents_inbound::attachment::DocumentAttachmentService;
use email_inbound::attachment::EmailAttachmentService;
use entity_access_core::service::EntityAccessServiceImpl;
use entity_access_outbound::PgAccessRepository;
use entity_registry_core::NonUserOwners;
use macro_auth::InternalApiKey;
use notification_core::service::SqsNotificationIngress;
use notification_outbound::queue::SqsQueue;
use search_service_client::SearchServiceClient;
use sqlx::PgPool;
use static_file_inbound::attachment::StaticFileAttachmentService;
use static_file_outbound::CdnStaticFileRepo;
use std::sync::{Arc, OnceLock};
use stream_core::StreamRepo;
use {
    macro_authorization_core::service::MacroAuthorizationServiceImpl,
    macro_authorization_inbound::MacroAuthorizationState,
    macro_authorization_outbound::MacroAuthJwtValidator,
};

/// Type alias for the entity access service.
pub type DcsEntityAccessService = EntityAccessServiceImpl<PgAccessRepository>;

/// Type alias for the authorization service.
pub type DcsAuthorizationService = MacroAuthorizationServiceImpl<MacroAuthJwtValidator>;

/// Type alias for the roles-and-permissions service backed by MacroDB.
pub type DcsUserPermissionsService =
    roles_and_permissions_core::service::UserRolesAndPermissionsServiceImpl<
        roles_and_permissions_outbound::pgpool::MacroDB,
    >;

/// The AI billing gate: reads plan allowances, credits, and overage state.
/// DCS never charges anyone.
pub type DcsAiBillingService = ai_billing_core::BillingServiceImpl<
    ai_billing_outbound::RolesTeamsEntitlementSource<
        DcsUserPermissionsService,
        teams_outbound::team_repo::TeamRepositoryImpl,
    >,
    ai_billing_outbound::PgUsageReader,
    ai_billing_outbound::PgBillingRepo,
    ai_billing_outbound::HttpPaymentGateway,
>;

/// Type alias for the chat model entitlement extractor wired to DCS services.
pub type DcsChatModelAccess = ai_chat_inbound::http::extractors::ChatModelAccess<
    DcsAuthorizationService,
    DcsUserPermissionsService,
>;

/// Type alias for the attachment provider wired to concrete DCS services.
pub type DcsAttachmentProvider = AttachmentProvider<
    DocumentAttachmentService<ToolDocumentService, ToolEntityAccessService>,
    EmailAttachmentService<ToolEmailService, ToolEntityAccessService>,
    ChatAttachmentService<PgChatRepo<PgBotsRepo>, ToolEntityAccessService>,
    ChannelAttachmentService<PgChannelsRepo, ToolEntityAccessService>,
    StaticFileAttachmentService<CdnStaticFileRepo>,
>;

/// Kafka-backed event broker with publish tasks tracked for graceful shutdown.
pub type DcsEventBroker = macro_event_broker_core::MacroEventBrokerService<
    macro_event_broker_outbound::kafka_event_publisher::KafkaEventPublisher,
    macro_event_broker_outbound::spawner::TrackedSpawner,
>;

/// Type alias for the message service wired to concrete DCS services.
pub type DcsMessageService =
    MessageServiceImpl<PgChatRepo<PgBotsRepo>, DcsAttachmentProvider, DcsEventBroker>;

#[cfg(test)]
pub(crate) mod test;
#[cfg(test)]
pub use test::test_api_context;
pub(crate) type NotificationIngressType = SqsNotificationIngress<SqsQueue>;

pub type DcsMemoryService =
    memory_core::service::MemoryServiceImpl<memory_outbound::pg_memory_repo::PgMemoryRepo>;

/// The AI cost service wired to the Postgres usage repo.
pub type DcsUsageService = ai_usage_core::service::UsageServiceImpl<ai_usage_outbound::PgUsageRepo>;

/// The `/connectors` routes' state over the process's connectors.
pub type DcsConnectorsRouterState = connectors_inbound::axum_router::ConnectorsRouterState<
    connectors_outbound::composition::Connectors,
    connectors_outbound::composition::ConnectorCatalog,
    DcsAuthorizationService,
>;

/// The public callback routes' state over the process's server sign-ins.
pub type DcsCallbacksState =
    connectors_inbound::callbacks::CallbacksState<connectors_outbound::composition::ServerSignIns>;

/// The import pipeline service, shared between the import router and the
/// chat toolset.
pub type DcsImportService = agent_tools::ToolImportService;

/// The onboarding orchestrator wired to the Postgres repo and the connectors.
pub type DcsOnboardingService = onboarding_core::service::OnboardingServiceImpl<
    onboarding_outbound::pg_onboarding_repo::PgOnboardingRepo,
    connectors_outbound::composition::Connectors,
>;

/// Redis-backed rate limiting for the web routes.
pub type WebRateLimiter = rate_limit_core::RateLimitServiceImpl<
    rate_limit_outbound::redis::RedisRateLimitAdapter<redis::Client>,
>;

#[derive(Clone, FromRef)]
pub struct ApiContext {
    pub db: PgPool,
    pub sqs_client: Arc<sqs_client::SQS>,
    pub document_storage_client: Arc<DocumentStorageServiceClient>,
    pub search_service_client: Arc<SearchServiceClient>,
    pub email_service_client_external: Arc<email_service_client::EmailServiceClientExternal>,
    pub authorization_state: MacroAuthorizationState<DcsAuthorizationService>,
    pub user_permissions_service: Arc<DcsUserPermissionsService>,
    /// Whether a team bot with no acting user may own what it creates.
    pub non_user_owners: NonUserOwners,
    /// Plan allowance gate for AI requests.
    pub ai_billing: Arc<DcsAiBillingService>,
    /// Shared admission for new AI operations, after authorization.
    pub ai_admission: Arc<dyn ai_billing_core::AiAdmissionService>,
    /// General named decisions, with admission and metering in the Jev domain.
    pub decisions: Arc<dyn jev_classifier_core::decisions::DecisionService>,
    /// Bounded, one-call completions without discovery or an agent loop.
    pub tool_free_completions:
        Arc<dyn crate::cognition::service::structured_completion::ToolFreeCompletion>,
    pub config: Arc<Config>,
    pub internal_api_key: InternalApiKey,
    pub notification_ingress_service: Arc<NotificationIngressType>,
    pub connection_repo: Arc<dyn ConnectionRepo>,
    pub connection_gateway_client: Arc<ConnectionGatewayClient>,
    pub soup_service: Arc<ToolSoupService>,
    pub email_service: Arc<ToolEmailService>,
    pub stream_repo: Arc<dyn StreamRepo>,
    pub document_tool_context: ToolDocumentToolContext,
    pub memory_service: Arc<DcsMemoryService>,
    pub usage_service: Arc<DcsUsageService>,
    pub properties_tool_context: ToolPropertiesToolContext,
    pub email_tool_context: ToolEmailToolContext,
    pub call_tool_context: ToolCallToolContext,
    pub tool_service_context: ToolServiceContext,
    pub all_tools: Arc<AiToolSet>,
    pub all_tools_prompt: Arc<dyn std::fmt::Display + Send + Sync>,
    pub entity_access_service: Arc<DcsEntityAccessService>,
    pub message_service: Arc<DcsMessageService>,
    pub ai_stream_registry: AiStreamRegistry,
    /// Per-user limit on `/web/search` and `/web/fetch`.
    pub web_rate_limiter: WebRateLimiter,
    /// Message translation with Redis cache and metered model.
    pub translation_service: Arc<
        message_translation_core::TranslationService<
            message_translation_outbound::RedisTranslationCache,
            message_translation_outbound::GeminiTranslator,
        >,
    >,
    pub connectors_state: DcsConnectorsRouterState,
    pub callbacks_state: DcsCallbacksState,
    /// The connector service's pushed grant events, when this process is its
    /// client.
    pub connector_events: Option<connectors_outbound::connector::ConnectorEvents>,
    /// The public keys Macro publishes as the connector's client
    /// (`GET /connectors/jwks.json`); `None` answers 404.
    pub client_jwks: Option<connectors_outbound::composition::ClientJwks>,
    /// The process's connections, already decided by the rules: chat loads
    /// a user's MCP tools through them.
    pub connectors: connectors_outbound::composition::Connectors,
    pub granola_sync: Option<Arc<dyn granola_sync_core::service::SyncService>>,
    pub import_service: Arc<DcsImportService>,
    pub onboarding_service: Arc<DcsOnboardingService>,
    /// Kafka-backed macro event broker for publishing domain events.
    pub macro_event_broker: DcsEventBroker,
}

impl FromRef<ApiContext>
    for ai_chat_inbound::http::extractors::UserPermissionsState<DcsUserPermissionsService>
{
    fn from_ref(state: &ApiContext) -> Self {
        ai_chat_inbound::http::extractors::UserPermissionsState(
            state.user_permissions_service.clone(),
        )
    }
}

pub static GLOBAL_CONTEXT: OnceLock<ApiContext> = OnceLock::new();
