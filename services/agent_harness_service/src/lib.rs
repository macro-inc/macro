#![recursion_limit = "512"]
//! The agent harness service: its HTTP features and its composition root.
//!
//!
//! The hexagon lives in `crates/ai/sessions/agent_harness`; this binary is the shell
//! around it: it builds the Postgres repositories, the container
//! manager (Daytona, or local Docker when opted in), and a channel service with the full side-effect stack for
//! announcements, derives agent triggers from `macro.channels`, then drives
//! the orchestrator from the resulting `macro.agent_sessions` events.
//!
//! The service lives in this library, and `main.rs` only starts it, so the
//! crate compiles once and its build is shareable through the compiler cache
//! (a binary's own modules are neither).

// Modules shared with the OpenAPI binaries name this crate by its own name.
extern crate self as agent_harness_service;

pub mod cognition;
pub mod product_analytics;

mod agent_git;
mod agent_invites;
mod agent_removals;
mod agent_runtime_directory;
mod anthropic_gateway;
mod api;
mod bots_directory;
#[cfg(feature = "brain-bench")]
pub mod brain_bench;
mod brain_gateways;
mod brain_status;
mod browser_proxies;
mod captcha_gateway;
mod code_mode;
mod coding_agent;
mod coding_agents;
mod computers;
mod config;
mod containers;
mod conversation_admission;
mod external_session_requests;
mod fireworks_gateway;
mod harness_bindings;
mod internal_mcp;
mod internal_rpc;
mod model_providers;
mod operational_telemetry;
mod permission_policy;
mod preview;
mod public_mcp;
mod pull_request_archive;
mod routine_code;
mod routine_sessions;
mod runtime_commands;
mod runtime_gauges;
mod runtime_operations;
mod scheduling;
mod solver_runs;
mod speech_gateway;
mod subagent_key_models;
mod teammate_tasks;
mod teammates;
mod trigger;
mod voice_gateway;

#[cfg(test)]
mod test;
#[cfg(test)]
mod test_spans;

use std::{future::Future, pin::Pin, sync::Arc};

use agent_changes_core::pull_request::PullRequestChanges;
use agent_changes_inbound::axum_router::AgentChangesRouterState;
use agent_changes_outbound::postgres::PgChangesetRepo;
use agent_changes_outbound::s3::S3ChangesetBlobStore;
use agent_egress_core::approval::ToolApprovalService;
use agent_egress_core::service::EgressServiceImpl;
use agent_egress_outbound::forwarder::ReqwestForwarder;
use agent_egress_outbound::github_tokens::GithubAppTokens;
use agent_egress_outbound::mcp_credentials::ConnectorsMcpCredentials;
use agent_egress_outbound::session_authority::StoredTokenSessionAuthority;
use agent_fold_core::service::FoldedMessageService;
use agent_harness_core::model_load::AgentModelsServiceImpl;
use agent_harness_core::ports::AgentRuntimeDirectory as _;
use agent_harness_core::ports::LateBoundHeldToolCallObserver;
use agent_harness_core::service::AgentHarnessService;
use agent_harness_core::trigger_router::{
    RoutedTrigger, agent_trigger_bot_id, route_agent_trigger,
};
use agent_harness_inbound::model_load::AgentModelsRouterState;
use agent_harness_inbound::repositories::AgentRepositoriesRouterState;
use agent_harness_inbound::runtime_gateway::RuntimeGatewayState;
use agent_harness_inbound::tool_approvals::{ToolApprovalsRouterState, tool_approvals_router};
use agent_harness_outbound::agent_prompt_composer::LexicalAgentPromptComposer;
use agent_harness_outbound::calendar_time_zones::CalendarTimeZones;
use agent_harness_outbound::channel_announcer::MessageAnnouncer;
use agent_harness_outbound::channel_prompt_context::MessagePromptContextAdapter;
use agent_harness_outbound::containers::HarnessContainers;
use agent_harness_outbound::cursor::{
    CursorContainerManager, CursorSessionStorage, PgCursorApiKeys, PostgresJournal,
};
use agent_harness_outbound::egress::EgressProvisioner;
use agent_harness_outbound::forward::RedisCommandForwarder;
use agent_harness_outbound::github_branches::GithubRepositoryBranches;
use agent_harness_outbound::github_repositories::GithubReachableRepositories;
use agent_harness_outbound::local::{LocalContainerManager, LocalSettings};
use agent_harness_outbound::notifications::IngressAgentSessionNotifier;
use agent_harness_outbound::routing::RoutedContainerManager;
use agent_harness_outbound::runtime_registry::{HarnessKeyedConnections, RuntimeRegistry};
use agent_harness_outbound::tool_approvals::{
    ReleaseHeldCallsOnTurnEnd, SessionToolApprovalAnnouncer,
};
use agent_inmem_core::engine::TurnEngine;
use agent_inmem_inbound::rig_engine::RigTurnEngine;
use agent_inmem_outbound::acp_mcp::AcpMcpConnector;
use agent_inmem_outbound::egress_mcp::EgressMcpClient;
use agent_inmem_outbound::local_attachments::StaticFileAttachmentTurnEngine;
use agent_inmem_outbound::log_frames::LogFrameSource;
use agent_inmem_outbound::manager::InMemAgentManager;
use agent_inmem_outbound::tool_catalog::McpToolCatalog;
use agent_runtime_directory::PgAgentRuntimeDirectory;
use agent_session_core::async_realtime::OrderedAsyncRealtime;
use agent_session_core::session_list_realtime::SessionListRealtime;
use agent_session_outbound::broker_lifecycle_publisher::BrokerLifecyclePublisher;
use agent_session_outbound::connection_gateway_realtime::ConnectionGatewayAgentSessionRealtime;
use agent_session_outbound::name_generator::HaikuAgentSessionNameGenerator;
use agent_session_outbound::postgres::PgAgentSessionRepo;
use agent_session_realtime_outbound::redis_stream::publisher::RedisLogStreamRealtime;
use agent_trigger_core::broker_events::AgentSessionMacroEvent;
use anyhow::Context as _;
use bot_id::BotId;
use bots_directory::PgBotDirectory;
use bots_outbound::pg_bots_repo::PgBotsRepo;
use channels_outbound::connection_gateway_realtime::ConnectionGatewayChannelRealtimePublisher;
use channels_outbound::contacts_dispatcher::ContactsChannelDispatcher;
use channels_outbound::notification_sender::NotificationChannelSender;
use channels_outbound::pg_channels_repo::PgChannelsRepo;
use channels_outbound::pg_side_effect_context::PgChannelSideEffectContext;
use coding_agent::PgCodingAgentSource;
use config::{Config, Environment};
use connection_gateway_client::ConnectionGatewayClient;
use containers::{InMemRuntime, RoutedContainers};
use cursor_api_key::cipher::CursorApiKeyCipher;
use cursor_cloud_agents_outbound::api::cursor_api_base_url;
use entity_registry_core::OwnerGrantPolicy;
use entity_registry_db_utils::OwnedEntityRegistrar;
use foreign_entity_core::service::ForeignEntityServiceImpl;
use foreign_entity_outbound::pg_foreign_entity_repo::PgForeignEntityRepo;
use github_outbound::connection_gateway_realtime::ConnectionGatewayGithubRealtime;
use github_outbound::github_sync_client::GithubSyncClientImpl;
use github_outbound::pg_github_sync_repo::PgGithubSyncRepo;
use github_outbound::pull_request_diff::GithubPullRequestDiffClient;
use github_pull_requests_core::broker::BrokerGithubPullRequestPublisher;
use github_pull_requests_outbound::pg_github_pull_request_repo::PgGithubPullRequestRepo;
use github_pull_requests_outbound::s3_patch_store::S3GithubPullRequestPatchStore;
use harness_bindings::{PgHarnessBindings, PgHarnessPresence, RUNTIME_CONNECTION_RENEW_EVERY};
use harnesses_outbound::pg_harness_repo::PgHarnessRepo;
use kafka_util::{GroupName, KafkaEventConsumer, consumer_span, record_span_error};
use lexical_client::LexicalClient;
use macro_auth::middleware::decode_jwt::JwtValidationArgs;
use macro_entrypoint::shutdown_signal;
use macro_event_broker_core::{
    MacroEvent as _, MacroEventBrokerService, MacroEventCollection as _, MacroEventConsumerService,
};
use macro_event_broker_inbound::kafka_event_consumer::KafkaConsumerAdapter;
use macro_event_broker_outbound::kafka_event_publisher::KafkaEventPublisher;
use model_providers::{
    CursorModels, InMemoryModels, MacrodModels, PgKnownModels, VisibleHarnessAccess,
};
use permission_policy::PgPermissionPolicySource;
use rdkafka::consumer::CommitMode;
use rdkafka::message::{BorrowedMessage, Message as _};
use service_urls::{AgentHarnessEgressUrl, ConnectionGatewayUrl, LexicalServiceUrl, McpServiceUrl};
use service_urls::{StaticFilePublicUrl, StaticFileServiceUrl};
use sqlx::postgres::PgPoolOptions;
use tokio_retry::{Retry, strategy::FixedInterval};
use tracing::Instrument as _;
use {
    agent_changes_core::service::AgentChangesService, agent_changes_core::service::CaptureOnTurnEnd,
};
use {
    agent_egress_outbound::macro_mcp::MacroApiTokenSigner,
    agent_egress_outbound::macro_mcp::WithMacroMcp,
};
use {
    agent_egress_outbound::tool_approvals::PgToolApprovalSignals,
    agent_egress_outbound::tool_approvals::PgToolApprovalStore,
};
use {
    agent_harness_core::model::AgentKind, agent_harness_core::model::AgentRuntimeConfig,
    agent_harness_core::model::HarnessCommand, agent_harness_core::model::HarnessDefaults,
    agent_harness_core::model::SessionDefaults, agent_harness_core::model::SessionRepository,
    agent_harness_core::model::StaticFileLinks,
};
use {
    agent_harness_outbound::daytona::DaytonaApiKey as DaytonaApiKeySecret,
    agent_harness_outbound::daytona::DaytonaContainerManager,
    agent_harness_outbound::daytona::DaytonaSettings, agent_harness_outbound::daytona::Snapshot,
};
use {agent_session_core::model::AgentMcpServers, agent_session_core::model::ReplicaId};
use {agent_session_core::ports::NoOpRealtime, agent_session_core::ports::SessionOwnership as _};
use {
    agent_session_core::service::AgentSessionService,
    agent_session_core::service::AgentSessionServiceImpl,
};
use {
    agent_session_inbound::axum_router::AgentSessionControlState,
    agent_session_inbound::axum_router::AgentSessionRouterState,
    agent_session_inbound::axum_router::CreateSessionState,
};
use {
    channels_core::side_effects::ChannelSideEffectService,
    channels_core::side_effects::SpawnedChannelEventDispatcher,
};
use {
    github_core::service::InstallationTokenConfig, github_core::service::InstallationTokenService,
    github_core::service::ReachableRepositoriesService,
};
use {
    github_pull_requests_core::service::GithubPullRequestChangesetStore,
    github_pull_requests_core::service::GithubPullRequestServiceImpl,
};
use {
    macro_authorization_core::models::InternalAuthConfig,
    macro_authorization_core::service::MacroAuthorizationServiceImpl,
    macro_authorization_inbound::MacroAuthorizationState,
    macro_authorization_outbound::MacroAuthJwtValidator,
    macro_authorization_outbound::PgBotAuthorizationRepo,
    macro_authorization_outbound::PgBotAuthorizer,
    macro_authorization_outbound::PgHarnessAuthorizationRepo,
    macro_authorization_outbound::PgHarnessAuthorizer,
    macro_authorization_outbound::PgUserApiKeyAuthorizationRepo,
    macro_authorization_outbound::PgUserApiKeyAuthorizer,
};

use runtime_commands::consume_runtime_commands;
use {
    agent_session_core::ports::NoOpAgentSessionNameGenerator,
    agent_session_core::ports::NoOpTurnObserver,
};

/// Consumer group owning this harness's agent-session offsets.
///
/// TODO: one group per bot deployment. Two bots sharing this name would
/// split partitions between them and each miss half its events; fine while
/// exactly one harness deployment exists.
struct AgentHarnessConsumerGroup;

const RUNTIME_COMMAND_CONSUMER_ATTEMPTS: usize = 5;

/// How often sessions waiting for a fan-out slot are woken.
const FANOUT_SWEEP_INTERVAL: std::time::Duration = std::time::Duration::from_secs(5);
/// Routine code programs the harness runs at once. Steps beyond it wait for a
/// slot before their credential is minted, so they never queue in the executor.
const ROUTINE_CODE_SLOTS: usize = 4;
/// Type checks the harness runs at once. A check takes about a second of one
/// core and 250 MB; every attended program is checked before it runs, and
/// routines are checked when saved.
const CODE_CHECK_SLOTS: usize = 4;
/// Checks waiting for a slot, beyond which one fails as busy: every program
/// the session (8 running + 16 queued) and public (4 + 8) executors admit at
/// once, plus routine saves.
const CODE_CHECK_QUEUE: usize = 48;
/// Calls of one SDK operation a routine code step may make; sessions get 200.
const ROUTINE_CALLS_PER_OPERATION: u32 = 1000;

impl GroupName for AgentHarnessConsumerGroup {
    const GROUP_NAME: &'static str = "agent-harness-service";
}

macro_event_broker_core::declare_topics!(DeclaredMacroEvent: AgentSessionMacroEvent);

type HarnessKafkaAdapter = KafkaConsumerAdapter<AgentHarnessConsumerGroup, DeclaredMacroEvent>;
type HarnessConsumer = MacroEventConsumerService<DeclaredMacroEvent, HarnessKafkaAdapter>;

/// The model a stored chat choice runs on: itself while the chat catalog
/// offers it, else its release channel's current release there.
fn current_chat_model(model: &str) -> &str {
    agent_loop::current_model(model, ai_chat_core::models::CHAT_MODELS)
}

fn commit_message(consumer: &HarnessConsumer, message: &BorrowedMessage<'_>) -> anyhow::Result<()> {
    consumer
        .inner()
        .commit_message(message, CommitMode::Sync)
        .map_err(|error| anyhow::anyhow!("failed to commit agent session offset: {error:?}"))
}

type HarnessWork =
    Pin<Box<dyn Future<Output = agent_harness_core::error::Result<()>> + Send + 'static>>;

struct PendingHarnessWork {
    session_id: agent_session_core::model::AgentSessionId,
    span: tracing::Span,
    work: HarnessWork,
    description: &'static str,
}

/// Compose the single per-session experiment resolver for this deployment.
///
/// Every experiment defaults OFF (`ExperimentDefaults::prod()`) and is read
/// from the deployment's flag source: PostHog in dev and prod, the local
/// stack's flagPig locally (flip `subagent-orchestrator` there).
fn build_experiment_resolver(
    feature_flags: Option<feature_flags_outbound::FeatureFlagsClient>,
) -> (
    Arc<dyn agent_inmem_core::experiments::ExperimentResolver>,
    agent_inmem_core::experiments::AgentExperiments,
) {
    use agent_inmem_core::experiments::{
        ExperimentDefaults, FlaggedExperimentResolver, StaticExperiments,
    };

    let defaults = ExperimentDefaults::prod();
    let deployment_experiments = defaults.apply(Default::default());
    let resolver: Arc<dyn agent_inmem_core::experiments::ExperimentResolver> = match feature_flags {
        Some(flags) => Arc::new(FlaggedExperimentResolver::new(flags, defaults)),
        None => Arc::new(StaticExperiments(deployment_experiments)),
    };
    (resolver, deployment_experiments)
}

/// Bridges [`code_mode::SessionScopes`] into [`agent_inmem_core::experiments::SessionScopeGuard`],
/// failing closed (`true`) when scope lookup fails so delegation stays disabled.
struct HarnessSessionScopeGuard(Arc<dyn code_mode::SessionScopes>);

impl agent_inmem_core::experiments::SessionScopeGuard for HarnessSessionScopeGuard {
    fn is_scoped(
        &self,
        session: agent_session_core::model::AgentSessionId,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = bool> + Send + '_>> {
        Box::pin(async move {
            match self.0.scope(session.as_uuid()).await {
                Ok(scope) => scope.is_some(),
                Err(error) => {
                    tracing::error!(
                        ?error,
                        %session,
                        "could not read session scope; disabling delegation"
                    );
                    true
                }
            }
        })
    }
}

/// Gates `/agent-sessions/{session_id}/subagents*` HTTP endpoints through the
/// deployment's single [`agent_inmem_core::experiments::ExperimentResolver`].
struct ExperimentSubagentGate(Arc<dyn agent_inmem_core::experiments::ExperimentResolver>);

impl agent_session_inbound::axum_router::subagents::SubagentFeatureGate for ExperimentSubagentGate {
    fn is_enabled<'a>(
        &'a self,
        owner: &'a macro_user_id::user_id::MacroUserIdStr<'_>,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = bool> + Send + 'a>> {
        Box::pin(async move { self.0.resolve(owner).await.subagent_orchestrator })
    }
}

/// TypeSafe's Jev at [`service_urls::TypesafeApiUrl`], so a local stack
/// can point it at a stand-in with `OVERRIDE_TYPESAFE_API_URL`.
fn typesafe_jev(api_key: &str) -> anyhow::Result<jev_classifier_outbound::SystemOneJev> {
    let url = service_urls::TypesafeApiUrl::new()?;
    jev_classifier_outbound::SystemOneJev::typesafe_at(api_key, url.as_ref()).with_context(|| {
        format!(
            "TypeSafe's API base {url} is unusable; check {}",
            url.override_env_var_name()
        )
    })
}

fn macro_mcp_endpoint(base_url: &McpServiceUrl) -> Result<url::Url, url::ParseError> {
    // Append rather than Url::join("/mcp"), which would discard the gateway prefix.
    url::Url::parse(&format!("{}/mcp", base_url.trim_end_matches('/')))
}

// Share the exact authenticated internal router between the listener and the
// in-process MCP transport; internal tools are not third-party egress apps.
fn internal_mcp_handler(app: axum::Router) -> agent_inmem_outbound::egress_mcp::InternalMcpHandler {
    use http_body_util::BodyExt as _;
    use tower::ServiceExt as _;
    Arc::new(move |request| {
        let app = app.clone();
        Box::pin(async move {
            let response = match app.oneshot(request.map(axum::body::Body::new)).await {
                Ok(response) => response,
                Err(never) => match never {},
            };
            response.map(|body| {
                body.map_err(|error| -> agent_egress_core::model::BoxError { Box::new(error) })
                    .boxed_unsync()
            })
        })
    })
}

pub async fn run() -> anyhow::Result<()> {
    agent_harness_outbound::install_tls_provider();
    // AWS first, because the config's secrets resolve through Secrets Manager.
    let aws_config = macro_aws_config::get_macro_aws_config().await;
    let secrets = secretsmanager_client::SecretsManager::new(aws_sdk_secretsmanager::Client::new(
        &aws_config,
    ));
    let config = Config::from_env()?
        .resolve_remote_secrets(Environment::new_or_prod(), &secrets)
        .await
        .context("failed to resolve agent harness service secrets")?;
    // Both CAPTCHA keys are required and non-blank: solving is never off.
    config.validate_captcha_keys()?;
    let flag_settings = feature_flags_outbound::FlagSettings::new(
        config.feature_flags_source,
        config.feature_flags_refresh_secs,
        config.environment,
    )
    .map_err(|error| anyhow::anyhow!("invalid feature flag configuration: {error}"))?;
    let computer_fleet = config.computer_fleet()?;
    let non_user_owners = config.non_user_owners()?;
    let bot_id = BotId::new_from_uuid(config.harness_bot_id);
    let enable_dev_commands = matches!(
        config.environment,
        Environment::Local | Environment::Develop
    );
    // Unselected sessions use the in-process bot in every environment.
    // Explicit coding-agent selections still use their configured runtimes.
    let inmem_bot = bot_id::MACRO_NEW_BOT_ID;

    let pool = PgPoolOptions::new()
        .min_connections(1)
        .max_connections(config.database_max_connections)
        .connect(config.database_url.as_ref())
        .await
        .context("failed to connect to macrodb")?;

    // Built before the sessions rather than beside the other channel plumbing
    // below: this service owns the live actors, so it is where a session's
    // frames are streamed from.
    let connection_gateway = Arc::new(ConnectionGatewayClient::new(
        config.internal_api_key.clone(),
        ConnectionGatewayUrl::new()?.to_string(),
    ));

    // Sessions: persistence and live actors. The same repo answers every port,
    // as in the `document_storage_service` root - a session's actor writes its
    // log and pushes each frame at the channel's participants so a viewer sees
    // it happen.
    let session_registrar =
        OwnedEntityRegistrar::new(OwnerGrantPolicy::new(PgBotsRepo::new(pool.clone())));
    let session_list_policy = agent_session_core::list_visibility::SessionListPolicy {
        hide_agent_dms: config.hide_agent_dm_sessions,
    };
    let session_repo = PgAgentSessionRepo::new(pool.clone(), session_registrar.clone())
        .with_list_policy(session_list_policy);
    session_list_policy.reconcile(&session_repo).await?;
    let entity_access = Arc::new(entity_access_core::service::EntityAccessServiceImpl::new(
        entity_access_outbound::PgAccessRepository::new(pool.clone()),
    ));
    // Frames reach the owner plus whoever currently holds session access,
    // which for a document-born session follows the document's own grants.
    let session_audience = agent_session_core::audience::AuthorizedSessionAudience::new(
        session_repo.clone(),
        (*entity_access).clone(),
        agent_session_outbound::connection_gateway_realtime::ConnectionGatewaySessionSubscriptions(
            connection_gateway.clone(),
        ),
    );
    // One ownership identity for the whole process. Both attach-capable
    // service instances below live here, so they share it.
    let replica = ReplicaId::mint();
    tracing::info!(%replica, "harness replica identity");
    // Bound to the harness once it exists (it is built *from* this service);
    // both attach-capable service instances report turns to the same one.
    let turn_observer = Arc::new(agent_session_core::ports::LateBoundTurnObserver::new());
    // One broker for channel side effects and session lifecycle facts alike;
    // every session service instance publishes lifecycle through the same
    // adapter, so a rename from any of them lands on the topic.
    let broker = MacroEventBrokerService::new(
        KafkaEventPublisher::new(config.kafka_brokers.as_ref())
            .context("failed to create kafka event publisher")?,
        macro_event_broker_outbound::spawner::GlobalSpawner,
    );
    // A session's viewers hear its list-field changes as Soup patches, which the GraphQL process
    // already streams to each of them: their Soup lists re-read the row. Signals run off the
    // publishing task.
    let session_list_signal = soup_realtime_outbound::agent_sessions::SoupSessionListSignal(
        Arc::new(soup_realtime_core::service::SoupRealtimeServiceImpl::new(
            soup_realtime_outbound::entity_access::EntityAccessExpander::new(
                (*entity_access).clone(),
            ),
            soup_realtime_outbound::kafka_publisher::KafkaSoupRealtimePublisher::new(
                broker.clone(),
            ),
        )),
    );
    let session_list_tasks = tokio_util::task::TaskTracker::new();
    // An approved CRM deletion's patches to the deleted records' viewers.
    let crm_change_tasks = tokio_util::task::TaskTracker::new();
    let session_realtime_tasks = tokio_util::task::TaskTracker::new();
    let session_realtime_shutdown = tokio_util::sync::CancellationToken::new();
    let service_shutdown = tokio_util::sync::CancellationToken::new();
    let notifications = Arc::new(notification_core::service::SqsNotificationIngress {
        queue: notification_outbound::queue::SqsQueue::new(
            aws_sdk_sqs::Client::new(&aws_config),
            macro_queues::NotificationIngressQueue::new().to_string(),
        ),
    });
    let internal_rpc_credentials = macro_rpc::tls::InternalRpcCredentials::load()
        .context("failed to load internal RPC credentials (INTERNAL_RPC_CERTIFICATE, INTERNAL_RPC_PRIVATE_KEY, INTERNAL_RPC_CA_BUNDLE)")?;
    // Report our own certificate's expiry for as long as this process runs.
    let _internal_rpc_certificate_expiry =
        macro_rpc::tls::report_certificate_expiry(&internal_rpc_credentials.certificate_pem)
            .context("INTERNAL_RPC_CERTIFICATE is not a readable certificate")?;
    let auth_rpc_client = authentication_service_rpc::client::AuthRpcClient::connect(
        &service_urls::AuthServiceRpcUrl::new()?,
        &service_urls::AuthServiceRpcIdentity::new()?,
        &internal_rpc_credentials,
    )
    .context("failed to build the authentication service client")?;
    let dss_rpc_client: Arc<dyn document_storage_rpc::DynSearch> = Arc::new(
        document_storage_rpc::client::DocumentStorageRpcClient::connect(
            &service_urls::DocumentStorageServiceRpcUrl::new()?,
            &service_urls::DocumentStorageServiceRpcIdentity::new()?,
            &internal_rpc_credentials,
        )
        .context("failed to build the document storage service client")?,
    );
    let email_rpc_client = email_service_rpc::client::EmailRpcClient::connect(
        &service_urls::EmailServiceRpcUrl::new()?,
        &service_urls::EmailServiceRpcIdentity::new()?,
        &internal_rpc_credentials,
    )
    .context("failed to build the email service client")?;
    let (internal_rpc_listener, internal_rpc_local_addr) =
        internal_rpc::InternalRpcServer::bind(config.agent_harness_internal_rpc_port).await?;
    let peer_address_policy = if matches!(config.environment, Environment::Local) {
        agent_harness_outbound::forward::PeerAddressPolicy::local(internal_rpc_local_addr.port())
    } else {
        agent_harness_outbound::forward::PeerAddressPolicy::deployed(internal_rpc_local_addr.port())
    };
    let internal_rpc_address = match config
        .agent_harness_internal_rpc_advertise_addr
        .as_deref()
        .map(str::trim)
        .filter(|addr| !addr.is_empty())
    {
        Some(explicit) => {
            agent_harness_outbound::forward::validate_advertised_address_for_listener(
                explicit,
                internal_rpc_local_addr,
                peer_address_policy,
            )
            .context("invalid AGENT_HARNESS_INTERNAL_RPC_ADVERTISE_ADDR")?
        }
        None => agent_harness_outbound::forward::discover_replica_address(
            config.database_url.as_ref(),
            internal_rpc_local_addr,
            peer_address_policy,
        )
        .await
        .map_err(|error| {
            anyhow::anyhow!("failed to discover internal RPC peer address: {error}")
        })?,
    };
    let peer_spiffe_identity = agent_harness_rpc::peer_identity(match config.environment {
        Environment::Local => macro_rpc::server::SpiffeEnvironment::Local,
        Environment::Develop => macro_rpc::server::SpiffeEnvironment::Dev,
        Environment::Production => macro_rpc::server::SpiffeEnvironment::Prd,
    });

    let admission = ai_billing_outbound::composition::pg_admission_service(
        pool.clone(),
        teams_outbound::team_repo::TeamRepositoryImpl::new(pool.clone()),
        config.enable_ai_usage_enforcement,
        config.ai_pricing(),
    );
    // One recorder for everything this process meters: in-memory agent
    // turns, session naming, trigger inference, and repository selection.
    // Counted usage asks the authentication service (which owns Stripe) to
    // settle the payer, the same way document cognition does, so credits are
    // consumed and a reload follows an agent turn rather than the next
    // Billing page view.
    let recorder = ai_billing_outbound::composition::pg_settling_recorder(
        pool.clone(),
        teams_outbound::team_repo::TeamRepositoryImpl::new(pool.clone()),
        config.enable_ai_usage_enforcement,
        config.ai_pricing(),
        config.settlement_route(auth_rpc_client.clone()),
    );
    let input_service = Arc::new(universal_input_core::UniversalInputService::new(
        config
            .typesafe_api_key
            .value()
            .map(typesafe_jev)
            .transpose()?
            .map(|provider| jev_classifier_core::JevClassifier::new(provider, recorder.clone())),
        universal_input_core::temporal::WithTemporalExtraction::new(
            universal_input_core::search::WithSearchExtraction::new(
                universal_input_core::FallbackFieldExtractor::new(
                    universal_input_outbound::clairic::ClairicFieldExtractor::from_config(
                        &config.cloudflare_account_id,
                        &config.cloudflare_api_token,
                        recorder.clone(),
                    )?,
                    universal_input_outbound::AgentFieldExtractor::new(recorder.clone()),
                ),
            ),
            universal_input_outbound::temporal::AgentTemporalExtractor::new(recorder.clone()),
        ),
        admission.clone(),
    ));
    let thread_due_dates = Arc::new(
        universal_input_core::temporal::thread_due_date::ThreadDueDateService::new(
            universal_input_outbound::thread_due_date::AgentThreadFactExtractor::new(
                recorder.clone(),
            ),
            admission.clone(),
        ),
    );
    let reply_writer = Arc::new(email_reply_writer_core::ReplyWriterService::new(
        email_reply_writer_outbound::AgentReplyModel::new(recorder.clone()),
        email_reply_writer_core::ModelCatalog {
            free: ai_chat_core::models::FREE_MODEL,
            offered: ai_chat_core::models::model_access::CHAT_MODELS,
            current: current_chat_model,
        },
        Arc::new(scheduling::EntitlementPlans(
            ai_billing_outbound::composition::pg_entitlement_source(
                pool.clone(),
                teams_outbound::team_repo::TeamRepositoryImpl::new(pool.clone()),
            ),
        )),
        admission.clone(),
    ));
    let lifecycle_publisher = Arc::new(BrokerLifecyclePublisher::new(broker.clone()));
    // Shared with every replica: runtime command forwarding, model probes,
    // and the agent session log stream.
    let redis = redis::Client::open(config.redis_uri.as_ref())
        .context("failed to create the shared Redis client")?;
    let sessions = AgentSessionServiceImpl::new(
        session_repo.clone(),
        FoldedMessageService::new(session_repo.clone()),
        // Frames reach this process's viewers through the gateway and every
        // other process's through the Redis log stream (the GraphQL log
        // subscription). Decoupled per session onto a bounded FIFO worker so
        // gateway/Redis latency never stalls the ACP actor loop.
        OrderedAsyncRealtime::new(
            SessionListRealtime::new(
                RedisLogStreamRealtime::new(
                    ConnectionGatewayAgentSessionRealtime::new(
                        connection_gateway.clone(),
                        session_audience.clone(),
                    ),
                    redis.clone(),
                ),
                session_list_signal.clone(),
                session_list_tasks.clone(),
            ),
            session_realtime_tasks.clone(),
            session_realtime_shutdown.clone(),
        ),
        // After each finished turn Jev decides whether a generated name has
        // stopped fitting; only then does Haiku propose a new one. Without a
        // TypeSafe key, names stay as first generated.
        agent_session_core::name_generation::AdmittedAgentSessionNameGenerator::new(
            agent_session_core::name_generation::ClassifiedRetitle::new(
                HaikuAgentSessionNameGenerator::new(recorder.clone()),
                config
                    .typesafe_api_key
                    .value()
                    .map(typesafe_jev)
                    .transpose()?
                    .map(|provider| {
                        jev_classifier_core::JevClassifier::new(provider, recorder.clone())
                    }),
            ),
            admission.clone(),
        ),
        turn_observer.clone(),
        lifecycle_publisher.clone(),
        replica,
    );

    // Sessions with a command admitted but not yet resolved - shared with
    // every provider whose idle reaper closes a session's transport on its
    // own schedule, so a reaper never pulls the transport out from under a
    // command already on its way in. Built before the container managers
    // below (which read it) and handed to the harness after them (which
    // marks and clears it); nothing else needs to know its type.
    let pending_commands = agent_harness_core::pending::PendingCommands::new();

    // Containers: the sandbox provider (local Docker when a developer has
    // opted in, Daytona otherwise) plus Cursor cloud agents for the `@cursor`
    // bot, routed per session.
    // A sandbox's model calls go through the egress's Anthropic gateway on
    // its session token; no provider key enters a sandbox.
    let sandbox = if config.dev_dangerous_local_containers {
        if !matches!(config.environment, Environment::Local) {
            anyhow::bail!("DEV_DANGEROUS_LOCAL_CONTAINERS is only allowed when ENVIRONMENT=local");
        }
        let network = config.local_container_network.trim();
        if network.is_empty() {
            anyhow::bail!(
                "LOCAL_CONTAINER_NETWORK is required when DEV_DANGEROUS_LOCAL_CONTAINERS is set"
            );
        }
        HarnessContainers::Local(LocalContainerManager::new(LocalSettings {
            docker_binary: config.local_container_docker_binary.clone(),
            image: config.local_container_image.clone(),
            network: network.to_owned(),
        }))
    } else {
        // Credential-less boot is deliberate: external sessions need no
        // sandbox at all. A Daytona spawn without a key fails at spawn time
        // instead, loudly.
        if config.daytona_api_key.trim().is_empty() {
            tracing::warn!(
                "DAYTONA_API_KEY is unset: Daytona-backed sandboxes are unarmed; external agent sessions are unaffected"
            );
        }
        HarnessContainers::Daytona(DaytonaContainerManager::new(
            DaytonaSettings {
                api_url: config.daytona_api_url.clone(),
                api_key: DaytonaApiKeySecret::new(config.daytona_api_key.clone()),
                snapshot: Snapshot::new(config.daytona_snapshot.clone()),
            },
            pending_commands.clone(),
        ))
    };
    let container_shutdown = sandbox.clone();

    // Channel attachments reach a prompt as links the agent can fetch, so
    // the trigger router needs to know where static files are served from.
    let static_file_links = StaticFileLinks::new(StaticFileServiceUrl::new()?.to_string());

    // Tracks event publishes the in-memory agent's tool context starts;
    // closed and drained on shutdown so nothing is dropped mid-publish.
    let event_broker_tracker = tokio_util::task::TaskTracker::new();
    // Chat, completions and integrations read the same environment; their
    // secrets resolve here so the connectors below are built once, from it.
    let cognition_config = agent_harness_service::cognition::config::Config::from_env()?
        .resolve_remote_secrets(Environment::new_or_prod(), &secrets)
        .await
        .context("failed to resolve cognition secrets")?;
    // This process's one connectors composition: chat, code mode, routines,
    // agent app pins, the connector tools and the `/connectors` routes all
    // read users' connections through it. Native OAuth state shares the
    // Redis cognition's other state lives in.
    let connectors = integration_catalog::composition::compose(
        cognition_config.catalog_config().await?,
        pool.clone(),
        Arc::new(
            redis::Client::open(cognition_config.redis_host.as_ref())
                .context("failed to create the connectors Redis client")?,
        ),
        auth_rpc_client.clone(),
    )
    .map_err(|report| anyhow::anyhow!("failed to compose connectors: {report:?}"))?;

    // One real signed login to the connector, so a key or JWKS mistake
    // shows at deploy (an error naming the key), not on a user's first
    // connect. Never fails startup and turns nothing on.
    connectors.start();

    // The connection services every consumer below binds on.
    let connectors_service = Arc::new(connectors.connectors.clone());

    // Session egress reaches only public addresses, except on a local stack
    // whose MCP and preview services sit on the compose network.
    let mcp_address_policy = public_address::AddressPolicy::for_environment(config.environment);

    // Every session's MCP servers: Macro's own under the reserved `macro`
    // slug, then the owner's connections as the connectors decide them. The
    // `macro` credential is signed inline with the same key
    // authentication_service holds; what this process hands out is always
    // single-user and minutes from expiry.
    let mcp_credentials = WithMacroMcp::new(
        // The connector service's connections are signed per request and go
        // only to its configured API origin (http on a local stack alone).
        ConnectorsMcpCredentials::new(Arc::clone(&connectors_service)).with_connector(
            agent_egress_outbound::mcp_credentials::ConnectorOrigin::new(
                url::Url::parse(service_urls::ConnectorApiUrl::new()?.as_str())
                    .context("the connector API is not a URL")?,
                matches!(config.environment, Environment::Local),
            ),
        ),
        MacroApiTokenSigner::new(
            pool.clone(),
            config.macro_api_token_issuer.as_ref(),
            config.macro_api_token_private_secret_key.as_ref(),
        ),
        macro_mcp_endpoint(&McpServiceUrl::new()?).context("MCP service endpoint is not a URL")?,
        // The one gate on cleartext: a local stack's mcp-service is dialed
        // across the compose bridge, where TLS would be theater. Everywhere
        // else, an http URL refuses to boot.
        matches!(config.environment, Environment::Local),
    )
    .context("the macro MCP upstream is misconfigured")?;

    // The egress proxy: one binary today, its own listener from the start.
    // Shared with the in-memory runtime, which calls it directly rather than
    // through that listener.
    // Tool calls in a turn somebody other than the owner prompted wait here
    // for the owner. The rows and their NOTIFY wake a hold on whichever
    // replica serves it; each state lands in the session's log for its
    // viewers, and a call that starts waiting notifies the owner.
    // The harness hears about each held call too, to tell the thread that
    // prompted the turn; it is built later, so it binds late.
    let held_tool_calls = Arc::new(LateBoundHeldToolCallObserver::new());
    let tool_approvals = Arc::new(ToolApprovalService::new(
        PgToolApprovalStore::new(pool.clone()),
        PgToolApprovalSignals::spawn(pool.clone()),
        SessionToolApprovalAnnouncer::new(
            sessions.clone(),
            IngressAgentSessionNotifier::new(Arc::clone(&notifications)),
            held_tool_calls.clone(),
            session_list_signal.clone(),
        ),
    ));
    let egress = Arc::new(
        EgressServiceImpl::new(
            StoredTokenSessionAuthority::new(PgAgentSessionRepo::new(
                pool.clone(),
                session_registrar,
            )),
            mcp_credentials,
            GithubAppTokens::new(InstallationTokenService::new(
                InstallationTokenConfig {
                    client_id: config.github_sync_app_client_id.clone(),
                    private_key_pem: config.github_sync_app_pem_secret_key.as_ref().to_owned(),
                },
                PgGithubSyncRepo::new(pool.clone()),
                GithubSyncClientImpl::default(),
            )),
            ReqwestForwarder::new(mcp_address_policy)?,
        )
        .with_preview_mcp(
            url::Url::parse(&format!("{}/mcp", service_urls::PreviewGatewayUrl::new()?))?,
            matches!(config.environment, Environment::Local),
        )?
        .with_owner_approvals(Arc::clone(&tool_approvals))
        // Each exchange through an owner's connection is recorded with who
        // served it, in the same sink as the connectors' own calls.
        .with_audit(Arc::clone(&connectors.audit))
        // Each account's MCP exchanges are paced per upstream, after
        // approvals, and a 429 is retried after its Retry-After.
        .with_actor_mcp(Arc::new(
            agent_egress_outbound::budgeted_mcp::BudgetedMcpTransport::new(
                Arc::new(
                    agent_egress_outbound::actor_mcp::HttpActorMcpTransport::new(
                        mcp_address_policy,
                    )?,
                ),
                agent_egress_outbound::budgeted_mcp::BudgetPolicy::DEFAULT,
            ),
        )),
    );

    // The proxy's public address, read once: the provisioner builds the
    // advertised server URLs from it and the in-memory client reads them back
    // against it, so the two must be the same string.
    let egress_base_url = AgentHarnessEgressUrl::new()?.to_string();

    // Notion imports started from sessions, public MCP, and the cognition
    // routes share these jobs and hand their runs over on shutdown.
    let import_jobs = agent_tools::ImportJobs::new();
    let mut tool_context = agent_tools::build_tool_service_context_from_env(
        pool.clone(),
        event_broker_tracker.clone(),
        import_jobs.clone(),
        config.enable_ai_usage_enforcement,
        config.ai_pricing(),
        recorder.clone(),
        Some(&connectors.connectors),
        // Lets agent sessions' `SendEmail` name a verified send-as alias in `from`.
        email_outbound::GmailSenderProvider::new(
            gmail_client::GmailClient::without_watch(),
            email_outbound::GmailTokenProviderImpl::lazy(
                redis.clone(),
                Arc::new(auth_rpc_client.clone()),
            ),
        ),
        &flag_settings,
        Arc::clone(&dss_rpc_client),
    )
    .await
    .context("failed to build the in-memory agent tool context")?;
    // Both tool contexts inside this process call the harness's own coding
    // agent and session action services in-process instead of looping back
    // through HTTP. Bound immediately after `harness` is constructed and
    // before any listener or consumer serves work.
    let late_bound_coding_agents = coding_agents::LateBoundCodingAgentToolContext::new();
    tool_context.coding_agent_tool_context = late_bound_coding_agents.tool_context();
    // Harness tools, public MCP, and cognition routes call this process's
    // scheduled-action service in-process instead of looping back through HTTP.
    let late_bound_routines = scheduling::in_process::LateBoundRoutineToolContext::new();
    tool_context.schedule_tool_context = late_bound_routines.tool_context();
    let cognition_runtime = agent_harness_service::cognition::build(
        cognition_config,
        agent_harness_service::cognition::CognitionDeps {
            db: pool.clone(),
            event_broker_tracker: event_broker_tracker.clone(),
            import_jobs: import_jobs.clone(),
            composed: &connectors,
            coding_agent_tool_context: late_bound_coding_agents.tool_context(),
            schedule_tool_context: late_bound_routines.tool_context(),
            auth_rpc_client: auth_rpc_client.clone(),
            search_service_client: Arc::clone(&dss_rpc_client),
        },
    )
    .await
    .context("failed to compose cognition APIs")?;
    // Harness tools, code-mode routing, and routine steps call this process's
    // cognition services in-process instead of looping back through HTTP.
    tool_context.cognition_tool_context = agent_tools::ToolCognitionToolContext {
        service: Some(Arc::clone(&cognition_runtime.cognition)),
    };
    let cognition_router = cognition_runtime.router.clone();
    let code_scratch = tempfile::tempdir()?;
    let code_runner = match &config.deno_binary {
        Some(binary) => {
            let runner = code_execution_outbound::deno::DenoRunner::new(
                binary.into(),
                code_scratch.path().to_owned(),
                128,
            )
            .await
            .map_err(|error| anyhow::anyhow!("invalid Deno runtime: {error}"))?;
            let runner: Arc<dyn code_execution_core::CodeRunner> = Arc::new(runner);
            // One checker for every executor: each attended program is
            // type-checked before it runs. Warm Deno's check cache in the
            // background so the first ExecuteCode call hits the hot SDK graph.
            let deno_checker = Arc::new(
                code_execution_outbound::deno::check::DenoChecker::new(
                    binary.into(),
                    code_scratch.path().join("checks"),
                    CODE_CHECK_SLOTS,
                    CODE_CHECK_QUEUE,
                    code_execution_core::Limits::default().max_source_bytes,
                )
                .await
                .map_err(|error| anyhow::anyhow!("invalid Deno type checker: {error}"))?,
            );
            {
                let warmer = Arc::clone(&deno_checker);
                tokio::spawn(async move {
                    warmer.warm_cache().await;
                });
            }
            let checker: Arc<dyn code_execution_core::ProgramChecker> = deno_checker;
            // Public MCP runs get their own admission budget so external
            // clients cannot exhaust the slots agent sessions rely on.
            let public = code_execution_core::ExecutionService::new(
                Arc::clone(&runner),
                Arc::clone(&checker),
                code_execution_core::Limits {
                    max_running: 4,
                    max_queued: 8,
                    ..Default::default()
                },
            )?;
            // Routines get their own budget too, below the host's priority and
            // with a CPU limit, so unattended code can't crowd out sessions.
            let routines = code_execution_core::ExecutionService::new(
                Arc::clone(&runner),
                Arc::clone(&checker),
                code_execution_core::Limits {
                    max_running: ROUTINE_CODE_SLOTS,
                    max_queued: 16,
                    max_cpu: Some(std::time::Duration::from_secs(10)),
                    background: true,
                    // A routine step is reviewed code that may update every
                    // row it was given, one call each; only a runaway loop
                    // gets this far.
                    max_calls_per_operation: ROUTINE_CALLS_PER_OPERATION,
                    ..Default::default()
                },
            )?;
            Some((
                code_execution_core::ExecutionService::new(
                    runner,
                    Arc::clone(&checker),
                    code_execution_core::Limits::default(),
                )?,
                public,
                routines,
                checker,
            ))
        }
        None => None,
    };
    // One flag client for every per-user agent rollout.
    let feature_flags = Some(
        feature_flags_outbound::FeatureFlagsClient::new(
            &flag_settings,
            config.posthog_api_key.as_ref(),
            std::time::Duration::from_secs(3),
        )
        .map_err(|error| anyhow::anyhow!("invalid feature flag configuration: {error}"))?,
    );
    let flag_refresh = flag_settings.refresh();
    // Code runs reach the SDK hosts through the host's forwarder where the
    // egress flag is on for the user they act as.
    let code_egress = code_mode::EgressRollout::new(feature_flags.clone());
    // Routine code steps run as their owner on the routines' executor.
    // Owners' zones from their primary calendars: routine code steps' run
    // time and the 9:00 a whole-day task date fires at.
    let owner_zones: Arc<dyn routine_code::OwnerTimeZones> =
        Arc::new(routine_code::CalendarTimeZones(Arc::clone(
            &tool_context.calendar_tool_context.occurrences,
        )));
    let routine_code = match &code_runner {
        Some((_, _, routines, checker)) => Some(
            routine_code::SdkRoutineCode::new(
                Arc::new(routines.clone()),
                Arc::clone(checker),
                MacroApiTokenSigner::new(
                    pool.clone(),
                    config.macro_api_token_issuer.as_ref(),
                    config.macro_api_token_private_secret_key.as_ref(),
                ),
                code_mode::sdk_endpoints()?,
                Arc::clone(&recorder),
                tool_context.cognition_tool_context.service.clone(),
                Arc::clone(&owner_zones),
            )
            .with_egress(code_egress.clone())
            .with_slots(ROUTINE_CODE_SLOTS),
        ),
        None => None,
    };
    let preview_router = preview::build(
        macro_config::ConfigLoader::load::<preview::config::Config>()?,
        config.database_url.as_ref(),
        pool.clone(),
        service_shutdown.clone(),
        event_broker_tracker.clone(),
    )
    .await
    .map_err(|error| anyhow::anyhow!("{error}"))?;
    // Suggestion generation sessions' code and tools are limited to reads
    // and their own writes, and background runs that send nothing to what
    // reaches nobody, wherever their credential is used.
    let session_scopes: Arc<dyn code_mode::SessionScopes> = Arc::new(code_mode::HarnessScopes {
        generations: Arc::new(
            suggestion_generation_outbound::pg_generation_repo::PgGenerationRepo::new(pool.clone()),
        ),
        runs: Arc::new(
            suggestions_outbound::pg_suggestion_repo::PgSuggestionRepo::new(pool.clone()),
        ),
    });
    // Agent permissions over the SDK kind table, the policy store and the
    // owner holds; each code runner gets its own gate.
    let permission_parts = code_mode::permissions::permission_parts(
        pool.clone(),
        session_repo.clone(),
        tool_approvals.clone(),
    );
    // Each turn's code-mode kind is kept by the session code mode, built
    // below; public-MCP runs attributed to a managed session read it too.
    let code_mode_kinds = Arc::new(code_mode::permissions::LateCodeModeKinds::default());
    let public_code_mode = match &code_runner {
        Some((_, public, _, _)) => Some(public_mcp::PublicCodeMode {
            service: Arc::new(
                agent_code_mode_core::UserCodeModeService::new(
                    Arc::new(public.clone()),
                    Arc::new(code_mode::UserRunCredentials {
                        egress: code_egress.clone(),
                        correlations: agent_correlation_outbound::PgCorrelationRepository(
                            pool.clone(),
                        ),
                        signer: MacroApiTokenSigner::new(
                            pool.clone(),
                            config.macro_api_token_issuer.as_ref(),
                            config.macro_api_token_private_secret_key.as_ref(),
                        ),
                        endpoints: code_mode::sdk_endpoints()?,
                        scopes: Arc::clone(&session_scopes),
                    }),
                    Arc::new(code_mode::user_programs::RedisUserPrograms(redis.clone())),
                )
                // A run attributed to a managed session (macrod's) follows that
                // session's turn: flag on, it is gated and held there.
                .with_permissions(agent_code_mode_core::UserPermissions {
                    sessions: Arc::new(code_mode::permissions::StoredSessions(
                        session_repo.clone(),
                    )),
                    turns: Arc::new(agent_code_mode_outbound::turns::SessionTurns(
                        session_repo.clone(),
                    )),
                    kinds: code_mode_kinds.clone(),
                    gate: permission_parts
                        .as_ref()
                        .map(|parts| parts.gate(Arc::new(public.clone()))),
                }),
            ),
        }),
        None => None,
    };
    let mcp_microsoft_sign_in = mcp_auth_proxy::domain::models::MicrosoftSignIn::default();
    if let Some(flags) = feature_flags.clone() {
        event_broker_tracker.spawn(feature_flags_core::polling::run(
            flags,
            feature_flags_core::polling::DefaultOffFlag {
                key: feature_flags_core::flags::ENABLE_MCP_MICROSOFT_SIGN_IN,
                name: "MCP Microsoft sign-in",
                context: feature_flags_core::ServiceContext::new("mcp-microsoft-sign-in"),
                set: {
                    let switch = mcp_microsoft_sign_in.clone();
                    move |enabled| switch.set(enabled)
                },
            },
            flag_refresh,
            service_shutdown.clone().cancelled_owned(),
        ));
    }
    let public_mcp_router = public_mcp::router(
        &config,
        &secrets,
        tool_context.clone(),
        pool.clone(),
        Arc::new(macro_kms::AwsKms::new(&aws_config)),
        macro_auth::middleware::decode_jwt::JwtValidationArgs::new_with_secret_manager(
            config.environment,
            &secrets,
        )
        .await?,
        event_broker_tracker.clone(),
        service_shutdown.clone(),
        public_code_mode,
        mcp_microsoft_sign_in,
        feature_flags
            .clone()
            .map(|flags| {
                anthropic_gateway::brain::BrainRollout::new(
                    agent_credentials::rollout::PgAgentCreators::new(pool.clone()),
                    flags,
                )
            })
            .unwrap_or_default(),
    )
    .await
    .context("failed to compose public MCP")?;
    // Session tasks are read as the owner through the same services Macro's own tools use.
    let task_directory = agent_harness_outbound::session_tasks::DocumentTaskDirectory::new(
        tool_context.document_tool_context.service.clone(),
        tool_context
            .document_tool_context
            .entity_access_service
            .clone(),
    );
    let owner_tool_gate: Arc<dyn agent_inmem_core::tool_gate::NativeToolGate> =
        Arc::new(code_mode::ScopedToolGate {
            inner: Arc::new(agent_inmem_outbound::approval_gate::OwnerApprovalGate::new(
                session_repo.clone(),
                Arc::clone(&tool_approvals),
            )),
            scopes: Arc::clone(&session_scopes),
        });
    let code_executor = code_runner.as_ref().map(|(runner, _, _, _)| {
        Arc::new(runner.clone()) as Arc<dyn code_execution_core::ProgramExecutor>
    });
    let code_mode_enabled = code_executor.is_some();
    let execution_store: Arc<dyn agent_code_mode_core::ExecutionStore> = Arc::new(
        agent_code_mode_outbound::postgres::PgExecutionStore::new(pool.clone()),
    );
    let execution_turns: Arc<dyn agent_code_mode_core::ExecutionTurns> = Arc::new(
        agent_code_mode_outbound::turns::SessionTurns(session_repo.clone()),
    );
    // A running execution reaches the apps its session's agent was given,
    // through the same egress credential resolution as the agent's own calls.
    let connected_apps = agent_code_mode_core::connected_apps::ConnectedAppService::new(
        Arc::clone(&execution_store),
        Arc::clone(&execution_turns),
        Arc::new(code_mode::connected_apps::SessionConnectedApps {
            egress: Arc::clone(&egress),
            provisioner: EgressProvisioner::new(
                Arc::clone(&connectors_service),
                egress_base_url.clone(),
            ),
            sessions: session_repo.clone(),
            gate: owner_tool_gate.clone(),
            connector_tools: tool_context.connector_tool_context.clone(),
        }),
    );
    // An agent teammate's scripts reach the apps its owner connected for it,
    // through the same egress credential resolution and call budgets.
    let teammate_apps = agent_code_mode_core::teammate_apps::TeammateAppService::new(
        Arc::new(code_mode::teammate_apps::TeamAgentTeammates(
            team_agents_outbound::pg_team_agents_repo::PgTeamAgentsRepo::new(pool.clone()),
        )),
        Arc::new(code_mode::teammate_apps::AccountConnectedApps {
            egress: Arc::clone(&egress),
            connections: Arc::clone(&connectors_service),
        }),
    );
    // A running program's `macro.ui.open`: the prompting person's own tab,
    // through the gateway, within budgets every replica shares.
    let ui_commands = agent_code_mode_core::ui_commands::UiCommandService::new(
        agent_code_mode_core::ui_commands::UiCommandPorts {
            store: Arc::clone(&execution_store),
            active: Arc::clone(&execution_turns),
            turns: Arc::new(code_mode::ui_commands::SessionUiTurns(session_repo.clone())),
            budgets: Arc::new(code_mode::ui_commands::RedisUiBudgets(
                rate_limit_core::RateLimitServiceImpl {
                    repo: rate_limit_outbound::redis::RedisRateLimitAdapter {
                        redis: redis.clone(),
                    },
                },
            )),
            delivery: Arc::new(code_mode::ui_commands::GatewayUiDelivery(
                connection_gateway.clone(),
            )),
        },
        agent_code_mode_core::ui_commands::NavigableRoutes::generated()
            .context("the generated agent route table does not parse")?,
    );
    let code_mode: Arc<dyn agent_code_mode_core::SessionCodeMode> = Arc::new(
        agent_code_mode_core::CodeModeService::new(
            code_executor.clone(),
            Arc::new(code_mode::RunCredentials {
                egress: code_egress.clone(),
                correlations: agent_correlation_outbound::PgCorrelationRepository(pool.clone()),
                signer: MacroApiTokenSigner::new(
                    pool.clone(),
                    config.macro_api_token_issuer.as_ref(),
                    config.macro_api_token_private_secret_key.as_ref(),
                ),
                gate: owner_tool_gate.clone(),
                endpoints: code_mode::sdk_endpoints()?,
                scopes: Arc::clone(&session_scopes),
            }),
            execution_store,
            execution_turns,
            Arc::new(code_mode::images::StaticFileModelImages(
                static_file_service_client::StaticFileServiceClient::with_timeout(
                    config.internal_api_key.clone(),
                    service_urls::StaticFileServiceUrl::new()?.to_string(),
                    std::time::Duration::from_secs(10),
                ),
            )),
        )
        // Agent permissions (`enable-agent-permissions`): each turn's
        // code-mode kind follows the owner's flag, and a flag-on turn's
        // programs go through the gate.
        .with_permissions(
            Arc::new(code_mode::permissions::PermissionsFlag::new(
                feature_flags.clone(),
            )),
            code_executor
                .clone()
                .zip(permission_parts.as_ref())
                .map(|(executor, parts)| parts.gate(executor)),
        ),
    );
    code_mode_kinds.bind(code_mode.clone());
    let session_metadata_realtime = SessionListRealtime::new(
        ConnectionGatewayAgentSessionRealtime::new(
            connection_gateway.clone(),
            session_audience.clone(),
        ),
        session_list_signal.clone(),
        session_list_tasks.clone(),
    );
    let auto_archive_settings = agent_session_core::auto_archive::AutoArchiveService::new(
        session_repo.clone(),
        session_metadata_realtime.clone(),
    );
    let pull_request_archive = agent_session_core::auto_archive::AutoArchiveService::new(
        session_repo.clone(),
        session_metadata_realtime.clone(),
    );
    let runtime_close_archive = agent_session_core::auto_archive::AutoArchiveService::new(
        session_repo.clone(),
        session_metadata_realtime.clone(),
    );
    let session_tasks: Arc<dyn agent_session_core::session_task::SessionTasks> =
        Arc::new(agent_session_core::session_task::SessionTaskService::new(
            session_repo.clone(),
            session_repo.clone(),
            task_directory,
            agent_harness_outbound::session_tasks::GithubTaskPullRequestLinker::new(
                github_core::service::PullRequestTaskLinkService::new(
                    InstallationTokenConfig {
                        client_id: config.github_sync_app_client_id.clone(),
                        private_key_pem: config.github_sync_app_pem_secret_key.as_ref().to_owned(),
                    },
                    PgGithubSyncRepo::new(pool.clone()),
                    GithubSyncClientImpl::default(),
                    GithubPullRequestServiceImpl::new(
                        ForeignEntityServiceImpl::new(PgForeignEntityRepo::new(pool.clone())),
                        PgGithubPullRequestRepo::new(pool.clone()),
                    )
                    .with_event_publisher(BrokerGithubPullRequestPublisher(broker.clone())),
                    ConnectionGatewayGithubRealtime::new((*connection_gateway).clone()),
                ),
            ),
            session_metadata_realtime.clone(),
            service_urls::AppServiceUrl::new()?.as_ref(),
        ));
    let session_pull_requests: Arc<dyn agent_session_core::pull_request::SessionPullRequests> =
        Arc::new(
            agent_session_core::pull_request::SessionPullRequestService::new(
                session_repo.clone(),
                session_metadata_realtime,
                session_tasks.clone(),
            ),
        );
    // The MCP connector feeds the harness, while review presentation needs that
    // harness. Fill this startup-only cell before any HTTP or agent work is served.
    let reviews_cell = Arc::new(std::sync::OnceLock::new());
    let internal_mcp = internal_mcp::router(
        Arc::new(session_repo.clone()),
        {
            // The egress URL already carries any computer-facing override.
            let mut urls = vec![egress_base_url.as_str()];
            urls.extend(config.external_egress_base_url.as_deref());
            internal_mcp::configured_hosts(&urls)?
        },
        internal_mcp::InternalTools {
            service: session_pull_requests.clone(),
            tasks: session_tasks.clone(),
            code_mode: code_mode_enabled.then(|| code_mode.clone()),
            cognition: tool_context.cognition_tool_context.service.clone(),
            reviews: reviews_cell.clone(),
            gate: owner_tool_gate.clone(),
            app_url: service_urls::AppServiceUrl::new()?.as_str().into(),
            permissions: permission_parts.as_ref().map(|parts| parts.settings()),
        },
    );
    // One connector for the agent and the telemetry catalog. It pools each
    // server's session for the life of the egress token, so a replaced agent
    // task and the catalog's listing reuse the handshake instead of opening
    // a second set of clients and dropping them when the listing ends.
    let mcp_connector = Arc::new(AcpMcpConnector::new(
        EgressMcpClient::new(Arc::clone(&egress), &egress_base_url)
            .with_external_base_url(config.external_egress_base_url.as_deref())
            .with_internal_mcp(internal_mcp_handler(internal_mcp.clone())),
    ));
    let tool_catalog: Arc<dyn agent_session_core::ports::SessionToolCatalog> =
        Arc::new(McpToolCatalog::new(Arc::clone(&mcp_connector)));
    let sessions = sessions.with_tool_catalog(Arc::clone(&tool_catalog));

    let memory_service =
        agent_tools::memory::build_memory_service(pool.clone(), tool_context.clone());
    // A delegating session's runs open through the harness, which is built
    // from this engine, so the engine gets them late-bound.
    let (experiment_resolver, deployment_experiments) =
        build_experiment_resolver(feature_flags.clone());
    let subagent_runs =
        Arc::new(agent_session_core::subagent_runs::LateBoundSubagentRuns::default());
    let subagent_turns = Arc::new(agent_session_core::subagent_runs::SubagentTurnWatch::default());
    let mut inmem_engine = RigTurnEngine::new(memory_service, tool_context.clone())
        .with_gate(owner_tool_gate)
        .with_experiments(Arc::clone(&experiment_resolver))
        .with_session_scope_guard(Arc::new(HarnessSessionScopeGuard(Arc::clone(
            &session_scopes,
        ))))
        .with_subagents(subagent_runs.clone());
    if deployment_experiments.first_delegate_sdk_guidance {
        inmem_engine = inmem_engine.with_subagent_turn_watch(Arc::clone(&subagent_turns));
    }
    let gemini_4_key = config.gemini_4_api_key();
    if let Some(key) = gemini_4_key {
        let carbon_enabled =
            Config::gemini_4_carbon_standard_rate_started(chrono::Utc::now().date_naive());
        inmem_engine =
            inmem_engine.with_gemini_4_client(agent_loop::Gemini4Client::new(key, carbon_enabled)?);
    }
    let inmem_model_engine: Arc<dyn TurnEngine> = Arc::new(inmem_engine);
    // Normalize uploaded images before any provider sees them. In addition to
    // making local URLs reachable, this supplies the MIME type Gemini requires
    // and decodes formats that providers cannot consume directly.
    let public_base = StaticFilePublicUrl::new()?.parse_url()?;
    let cdn_base = match (&config.environment, macro_aws_config::LocalAwsUrl::new()) {
        (Environment::Local, Some(local_aws)) => format!(
            "{}/{}",
            local_aws.as_ref().trim_end_matches('/'),
            config::StaticStorageBucket::new()?.as_ref(),
        ),
        _ => public_base.as_str().trim_end_matches('/').to_owned(),
    };
    let attachments = static_file_inbound::attachment::StaticFileAttachmentService::new(Arc::new(
        static_file_outbound::CdnStaticFileRepo::new(cdn_base),
    ));
    let inmem_model_engine: Arc<dyn TurnEngine> = Arc::new(StaticFileAttachmentTurnEngine::new(
        inmem_model_engine,
        public_base,
        attachments,
    )?);
    // Cold attaches (fresh spawns and post-restart resumes) rebuild
    // their model context from the same log every frame lands in.
    let frames = Arc::new(LogFrameSource::new(session_repo.clone()));
    let permissions_repo = roles_and_permissions_outbound::pgpool::MacroDB::new(pool.clone());
    let inmem_model_access: Arc<dyn agent_inmem_core::model_access::InMemModelAccess> =
        Arc::new(agent_inmem_core::model_access::PermissionModelAccess::new(
            roles_and_permissions_core::service::UserRolesAndPermissionsServiceImpl::new(
                permissions_repo,
            ),
        ));
    // Agents' own Anthropic and OpenAI keys, under the Cursor key's CMK this
    // role already decrypts with. Decrypt-only for the same reason as Cursor
    // keys: saving them is the authentication service's job. Only agents
    // whose owner is on a paid plan run on them. Session work runs on an
    // agent's usable key, else Macro usage admitted against the owner's
    // allowance: one decision for the harness and the in-memory runtime.
    let session_funding = agent_api_keys_core::SessionFunding::new(
        Arc::new(agent_api_keys_core::AgentKeyService::new(
            agent_api_keys_outbound::PgAgentKeyRepo::new(pool.clone()),
            agent_api_keys_outbound::KmsAgentKeyCipher::reader(macro_kms::AwsKms::new(&aws_config)),
            agent_api_keys_outbound::EntitlementKeyPlans::new(
                ai_billing_outbound::composition::pg_entitlement_source(
                    pool.clone(),
                    teams_outbound::team_repo::TeamRepositoryImpl::new(pool.clone()),
                ),
            ),
        )),
        admission.clone(),
    );
    let mut inmem_manager = InMemAgentManager::new(
        Arc::clone(&inmem_model_engine),
        frames,
        mcp_connector,
        Arc::clone(&inmem_model_access),
    )
    .with_session_funding(session_funding.clone())
    .with_code_mode_kinds(code_mode.clone())
    .with_dev_commands(enable_dev_commands);
    // Every Gemini model replays its thought signatures through this store.
    inmem_manager = inmem_manager.with_gemini_replays(Arc::new(
        agent_inmem_outbound::gemini_replay::PgGeminiReplayStore(pool.clone()),
    ));
    let inmem_manager = Arc::new(inmem_manager);
    let inmem = InMemRuntime {
        manager: Arc::clone(&inmem_manager),
    };
    // The sandbox provider serves every bot but the in-memory one, which the
    // router pulls out by bot id before the provider ever sees it.
    let inmem_sessions = AgentSessionServiceImpl::new(
        session_repo.clone(),
        FoldedMessageService::new(session_repo.clone()),
        NoOpRealtime,
        NoOpAgentSessionNameGenerator,
        turn_observer.clone(),
        lifecycle_publisher.clone(),
        replica,
    )
    .with_tool_catalog(Arc::clone(&tool_catalog));
    let sandbox_and_inmem = RoutedContainers::new(sandbox, Some(inmem), inmem_sessions);

    // Cursor sessions run on their owner's own Cursor account, so there is no
    // deployment-wide key to arm this with: the manager reads each session
    // owner's key at spawn. Decrypt-only — registering keys belongs to the
    // authentication service, and a harness that could encrypt would be a
    // harness whose IAM role grants more than it uses.
    let cursor_keys = PgCursorApiKeys::new(
        pool.clone(),
        CursorApiKeyCipher::reader(macro_kms::AwsKms::new(&aws_config)),
    );
    // Which repositories a session may work on is the owner's question, not
    // the deployment's: the same App credentials the egress proxy mints tokens
    // with, read in the other direction - from the user to their installations.
    let github_token_config = InstallationTokenConfig {
        client_id: config.github_sync_app_client_id.clone(),
        private_key_pem: config.github_sync_app_pem_secret_key.as_ref().to_owned(),
    };
    let reachable_repositories = Arc::new(GithubReachableRepositories::new(
        ReachableRepositoriesService::new(
            github_token_config.clone(),
            PgGithubSyncRepo::new(pool.clone()),
            GithubSyncClientImpl::default(),
        ),
    ));
    let repository_branches = Arc::new(GithubRepositoryBranches::new(
        InstallationTokenService::new(
            github_token_config,
            PgGithubSyncRepo::new(pool.clone()),
            GithubSyncClientImpl::default(),
        ),
    ));
    let session_working_branches: Arc<
        dyn agent_session_core::working_branch::SessionWorkingBranches,
    > = Arc::new(
        agent_session_core::working_branch::SessionWorkingBranchService::new(
            session_repo.clone(),
            ConnectionGatewayAgentSessionRealtime::new(
                connection_gateway.clone(),
                session_audience.clone(),
            ),
        ),
    );
    let cursor_manager = CursorContainerManager::new(
        cursor_cloud_agents_inbound::acp::PipeAcpServer,
        cursor_keys.clone(),
        cursor_api_base_url(),
        CursorSessionStorage {
            sessions: session_repo.clone(),
            journal: PostgresJournal {
                pool: pool.clone(),
                replica,
            },
        },
        Arc::clone(&reachable_repositories),
        recorder.clone(),
        pending_commands.clone(),
    )
    // Cursor's own artifact links expire in fifteen minutes, so a
    // walkthrough's screenshots and recordings are re-hosted where every
    // other user-visible blob in Macro lives.
    .with_artifact_store(
        cursor_cloud_agents_outbound::static_file_artifacts::StaticFileArtifactStore::new(
            static_file_service_client::StaticFileServiceClient::new(
                config.internal_api_key.clone(),
                service_urls::StaticFileServiceUrl::new()?.to_string(),
            ),
        ),
    )
    .with_admission(admission.clone())
    .with_pull_requests(session_pull_requests.clone())
    .with_working_branches(session_working_branches);
    let codex_connections: Option<Arc<dyn codex_connection_core::ConnectionService>> = config
        .codex_oauth_kms_key_id()
        .map(|key| {
            let cipher = codex_connection_outbound::cipher::KmsStateCipher::writer(
                macro_kms::AwsKms::new(&aws_config),
                key.parse::<macro_kms::KmsKeyId>()?,
            );
            let repository = codex_connection_outbound::postgres::PostgresRepository::new(
                pool.clone(),
                Arc::new(cipher),
            );
            let provider = codex_cloud_agents_outbound::openai::OpenAi::new()
                .map_err(|error| anyhow::anyhow!(error.to_string()))?;
            Ok::<Arc<dyn codex_connection_core::ConnectionService>, anyhow::Error>(Arc::new(
                codex_connection_core::ConnectionServiceImpl::new(Arc::new(repository), provider),
            ))
        })
        .transpose()?;
    let codex_provider = codex_cloud_agents_outbound::openai::OpenAi::new()
        .map_err(|error| anyhow::anyhow!(error.to_string()))?;
    let codex_journal_pool = pool.clone();
    let codex_manager = agent_harness_outbound::codex::CodexContainerManager::new(
        codex_cloud_agents_inbound::acp::PipeAcpServer,
        Arc::new(codex_provider),
        codex_connections.clone(),
        session_repo.clone(),
        Arc::new(move |id| {
            let journal = Arc::new(
                codex_cloud_agents_outbound::postgres_journal::PgCodexJournal::new(
                    codex_journal_pool.clone(),
                    id,
                    replica,
                ),
            );
            let activated = journal.clone();
            (
                journal,
                Box::new(move |claim| {
                    activated
                        .activate(claim.session, claim.replica, claim.fence)
                        .map_err(|e| {
                            agent_runtime_protocol_core::ports::TransportError::Client(
                                e.to_string(),
                            )
                            .into()
                        })
                }),
            )
        }),
    )
    .with_pull_requests(session_pull_requests);
    // Fixed system agents retain their deployment defaults. User/team agents
    // are resolved from agent_configs for every trigger so newly-created or
    // edited agents require no service restart.
    let mut fixed_runtimes = vec![(
        bot_id,
        AgentRuntimeConfig {
            kind: AgentKind::SandboxedCoder,
            model: config.harness_model.clone(),
            harness: config.harness_slug.clone(),
            instructions: String::new(),
            mcp_servers: AgentMcpServers::OwnerConnections,
        },
    )];
    fixed_runtimes.push((
        inmem_bot,
        AgentRuntimeConfig {
            kind: AgentKind::InMemory,
            model: config.inmem_model.clone(),
            harness: config.inmem_harness_slug.clone(),
            instructions: String::new(),
            mcp_servers: AgentMcpServers::OwnerConnections,
        },
    ));
    fixed_runtimes.push((
        bot_id::CURSOR_BOT_ID,
        AgentRuntimeConfig {
            kind: AgentKind::Cursor,
            model: config.harness_model.clone(),
            harness: "cursor".to_owned(),
            instructions: String::new(),
            mcp_servers: AgentMcpServers::OwnerConnections,
        },
    ));
    fixed_runtimes.push((
        bot_id::CODEX_BOT_ID,
        AgentRuntimeConfig {
            kind: AgentKind::CodexCloud,
            model: String::new(),
            harness: "codex-cloud".into(),
            instructions: String::new(),
            mcp_servers: AgentMcpServers::Selected {
                servers: Vec::new(),
            },
        },
    ));
    let runtime_directory =
        PgAgentRuntimeDirectory::new(PgBotsRepo::new(pool.clone()), fixed_runtimes.clone());
    // Logged because the failure mode this replaced was silent: a harness that
    // resolved no in-process bot booted healthy, passed its health check, and
    // dropped every in-process-bot mention as ForeignBot with nothing to show
    // for it.
    tracing::info!(
        bots = ?fixed_runtimes.iter().map(|(bot, _)| bot.as_uuid()).collect::<Vec<_>>(),
        in_process_bot = %inmem_bot.as_uuid(),
        environment = %config.environment,
        "agent harness serving bots"
    );
    let containers = RoutedContainerManager::new(
        sandbox_and_inmem,
        cursor_manager,
        codex_manager,
        session_repo.clone(),
    );

    let contacts_ingress = Arc::new(contacts_core::list_writes::ListWritesGate {
        inner: contacts_core::service::SqsContactsIngress {
            queue: contacts_outbound::ingress::SqsContactsQueue::new(
                aws_sdk_sqs::Client::new(&aws_config),
                macro_queues::ContactsQueue::new().to_string(),
            ),
        },
        writes: contacts_core::list_writes::ContactListWrites::new(
            feature_flags.clone(),
            flag_refresh,
        ),
    });
    // The same message service the storage API composes, so an announcement
    // posted here fans out exactly like a post through the API: channel side
    // effects for channel threads, document comment notifications for
    // discussions, and the common realtime and broker facts for both.
    let side_effects = ChannelSideEffectService::new(
        PgChannelSideEffectContext::new(pool.clone()),
        ConnectionGatewayChannelRealtimePublisher::new(connection_gateway.clone()),
        NotificationChannelSender::new(Arc::clone(&notifications)),
        ContactsChannelDispatcher::new(contacts_ingress),
    )
    .with_macro_event_broker(broker.clone());
    let lexical = LexicalClient::new(
        config.internal_api_key.clone(),
        LexicalServiceUrl::new()?.to_string(),
    );
    let message_realtime = messages_outbound::connection_gateway::ConnectionGatewayMessages(
        connection_gateway.clone(),
    );
    let message_delivery = messages_core::delivery::ParentMessagePublisher::new(
        channels_core::message_delivery::ChannelMessageDelivery::new(
            PgChannelsRepo::new(pool.clone()),
            SpawnedChannelEventDispatcher::new(side_effects),
            channels_outbound::pg_channel_reference_share_permissions::PgChannelReferenceSharePermissions::new(
                pool.clone(),
                entity_access.clone(),
            ),
            message_realtime.clone(),
            channels_outbound::pg_agent_creations::PgAgentCreations::new(
                pool.clone(),
            ),
        ),
        messages_core::delivery::DiscussionDelivery::new(
            messages_outbound::pg_discussion_context::PgDiscussionContext(pool.clone())
                .with_initiatives(
                    project_outbound::InitiativeMessageParentReader::new(
                        project_outbound::PgInitiativeRepo::new(pool.clone()),
                    ),
                    agent_tools::build_properties_service(pool.clone(), entity_access.clone()),
                )
                .with_crm(crm_outbound::lookup::PgCrmParentReader::new(pool.clone())),
            messages_outbound::entity_access_audience::EntityAccessMessageAudience(
                (*entity_access).clone(),
            ),
            message_realtime,
            messages_outbound::notification_sender::MessageNotificationSender(Arc::clone(
                &notifications,
            )),
        )
        .with_sharing(messages_outbound::pg_discussion_context::PgDiscussionContext(pool.clone())),
    );
    let message_service: Arc<dyn messages_core::api::MessageServiceApi> = Arc::new(
        messages_core::service::MessageService::new(
            messages_outbound::pg_message_repo::PgMessageRepository::new(pool.clone())
                .with_initiatives(project_outbound::InitiativeMessageParentReader::new(
                    project_outbound::PgInitiativeRepo::new(pool.clone()),
                ))
                .with_crm(crm_outbound::lookup::PgCrmParentReader::new(pool.clone())),
            messages_core::effects::MessageEffects::new(
                messages_outbound::broker::BrokerMessagePublisher::new(broker.clone()),
                messages_core::ports::NoMessageEventPublisher,
                message_delivery,
            ),
        )
        .with_group_recipients(channels_core::group_mentions::ChannelGroupRecipients(
            PgChannelsRepo::new(pool.clone()),
        ))
        .with_mention_extractor(lexical_mention_extractor::LexicalMentionExtractor::new(
            Arc::new(lexical.clone()),
        ))
        .with_references(
            messages_outbound::entity_access_audience::EntityAccessMessageReferences(
                (*entity_access).clone(),
            ),
        )
        .with_media_sizes(
            messages_outbound::static_media_sizes::StaticFileMediaSizes::new(
                static_file_service_client::StaticFileServiceClient::with_timeout(
                    config.internal_api_key.clone(),
                    service_urls::StaticFileServiceUrl::new()?.to_string(),
                    std::time::Duration::from_secs(10),
                ),
            ),
        ),
    );
    let announcer = MessageAnnouncer::new(
        message_service.clone(),
        Arc::clone(&entity_access),
        lexical.clone(),
    );
    let prompt_context =
        MessagePromptContextAdapter::new(message_service.clone(), Arc::clone(&entity_access));
    let prompt_composer = LexicalAgentPromptComposer::new(
        lexical,
        CalendarTimeZones::new(calendar_events_core::service::CalendarService::new(
            calendar_events_outbound::pg::PgCalendarRepository::new(pool.clone()),
        )),
    );

    // One connection per harness, shared by every session of every agent
    // bound to it. Held here because the gateway puts dialed-in sockets into
    // it and the harness takes sessions out of it. Attach/detach is mirrored
    // to the harnesses table so the settings page can show connection state.
    // Each dial also reports which sessions its runtime still serves, which
    // the harness loads once it exists below.
    let (live_sessions, mut live_session_reports) = tokio::sync::mpsc::unbounded_channel();
    // The commands agent computers' guest daemons are sent, and the outcomes
    // they answer, whichever replica holds their socket.
    let guest_store = hosted_runtimes_outbound::pg::PgGuests::new(pool.clone());
    let guest_commands = Arc::new(
        hosted_runtimes_core::guest::command::GuestCommandService::new(
            guest_store.clone(),
            computers::guest::RedisGuestCommandBus::new(redis.clone()),
        ),
    );
    // Macro computers: the fleet operator (when this deployment drives a
    // fleet) and presence that turns macrod connects into lifecycle events.
    let computer_operator = computers::operator(
        &config,
        computer_fleet,
        &pool,
        computers::HostedHarnesses::new(
            Arc::new(computers::harness_service(&pool)),
            Arc::new(computers::default_agent::BotDefaultAgents::new(
                bots_core::service::BotServiceImpl::new(
                    PgBotsRepo::new(pool.clone()),
                    broker.clone(),
                    computers::harness_service(&pool),
                ),
                PgBotsRepo::new(pool.clone()),
                pool.clone(),
            )),
            redis.clone(),
        ),
        Arc::clone(&notifications),
        Arc::clone(&guest_commands) as hosted_runtimes_core::guest::command::SharedGuestCommands,
    )
    .await?;
    // Agent teammates' computers, woken for messages, mentions and mail.
    let agent_waker = computer_operator
        .clone()
        .map(|operator| Arc::new(computers::agent_wake::CoalescedWaker::new(operator)));
    let message_waker = agent_waker.clone();
    let computer_tasks = tokio_util::task::TaskTracker::new();
    // Agent teammates' event logs, read by their computers.
    let teammate_events = Arc::new(teammate_events_core::service::TeammateEventService::new(
        teammate_events_outbound::pg::PgTeammateEventLog::new(pool.clone()),
        teammate_events_outbound::pg::PgEventSignals::listen(
            pool.clone(),
            &computer_tasks,
            service_shutdown.clone(),
        )
        .await,
    ));
    // Watching and driving agents' screens; the hold below keeps an agent's
    // brain waiting while a person drives its computer.
    let guest_screen = computers::screen::guest_screen::GuestScreen::new(
        computer_operator.as_ref().map(|_| {
            Arc::clone(&guest_commands) as hosted_runtimes_core::guest::command::SharedGuestCommands
        }),
        &computer_tasks,
        service_shutdown.clone(),
    );
    let screens: Arc<computers::screen::Screens> =
        Arc::new(computer_screen_core::service::ScreenService::new(
            computer_screen_outbound::pg::PgScreenRepo::new(pool.clone()),
            guest_screen,
            computer_screen_outbound::lease_changes::PgLeaseChanges::listen(
                pool.clone(),
                &computer_tasks,
                service_shutdown.clone(),
            )
            .await,
            computers::screen::access::HarnessScreenAccess::new(
                Arc::new(computers::harness_service(&pool)),
                feature_flags
                    .clone()
                    .map(hosted_runtimes_core::rollout::ComputerRollout::new)
                    .unwrap_or_default()
                    .with_allowlist(config.computer_rollout_allowlist()?),
                hosted_runtimes_outbound::pg::PgComputerAgents::new(pool.clone()),
            ),
            computers::screen::access::MacroPeople::new(pool.clone()),
        ));
    // Agents' status lines for the screen sockets, changes heard from
    // every replica.
    let screen_activity: Arc<computers::screen::ScreenActivity> =
        Arc::new(team_agents_core::activity::ActivityFeed::new(
            team_agents_outbound::pg_activity::PgActivityStore::new(pool.clone()),
            team_agents_outbound::pg_activity::PgActivityChanges::listen(
                pool.clone(),
                &computer_tasks,
                service_shutdown.clone(),
            )
            .await,
        ));
    // Releases lapsed leases nobody read, in case a notification was lost or
    // the process that would have read them died. One span per round.
    {
        let screens = Arc::clone(&screens);
        let shutdown = service_shutdown.clone();
        computer_tasks.spawn(async move {
            let mut every = tokio::time::interval(computer_screen_core::service::REAP_EVERY);
            loop {
                tokio::select! {
                    () = shutdown.cancelled() => return,
                    _ = every.tick() => {}
                }
                if let Err(error) = screens.reap().await {
                    tracing::warn!(error = ?error, "could not reap computer screen leases");
                }
            }
        });
    }
    // Every /brain/* route authenticates agents' keys through this one. A
    // take-over pauses only the agent's computer use (its runtime refuses
    // desktop and browser steps meanwhile), so only the routes that drive
    // the computer, CAPTCHA solving and its model, are held while a person
    // drives: replies, calls (speech) and everything else keep running.
    let brains: Arc<dyn anthropic_gateway::brain::BrainAuthenticator> = Arc::new(
        anthropic_gateway::brain::PgBrainAuthenticator::new(pool.clone()),
    );
    let computer_brains: Arc<dyn anthropic_gateway::brain::BrainAuthenticator> =
        Arc::new(anthropic_gateway::brain::HeldBrains::new(
            Arc::clone(&brains),
            Arc::clone(&screens),
            service_shutdown.clone(),
        ));
    // Every brain route serves only agents with agent teammates on for their
    // creator.
    let brain_rollout = feature_flags
        .clone()
        .map(|flags| {
            anthropic_gateway::brain::BrainRollout::new(
                agent_credentials::rollout::PgAgentCreators::new(pool.clone()),
                flags,
            )
        })
        .unwrap_or_default();
    // Agents' live status lines: reported on the egress listener, shown on
    // screen sockets through every replica's listener.
    let brain_status = brain_status::BrainStatus::new(
        pool.clone(),
        brain_rollout.clone(),
        team_agents_core::activity::ActivityReports::new(
            team_agents_outbound::pg_activity::PgActivityStore::new(pool.clone()),
            brain_status::HarnessActivityAudience::new(
                pool.clone(),
                PgChannelsRepo::new(pool.clone()),
                connection_gateway.clone(),
            ),
        ),
    );
    // Teammates refused because their payer is out of AI credits: paused by
    // the brain routes and, where this replica runs the computer operator,
    // swept every minute and woken once the payer can spend again.
    let credit_pauses = teammates::credit_pauses(
        pool.clone(),
        ai_billing_outbound::composition::pg_standing_reader(
            pool.clone(),
            teams_outbound::team_repo::TeamRepositoryImpl::new(pool.clone()),
            config.enable_ai_usage_enforcement,
            config.ai_pricing(),
        ),
    );
    match &agent_waker {
        Some(waker) => teammates::spawn_sweep(
            Arc::clone(&credit_pauses),
            Arc::clone(waker),
            &computer_tasks,
            service_shutdown.clone(),
        ),
        None => {
            tracing::info!("no computer operator: teammates paused for credits are not swept here")
        }
    }
    // The agent's own model calls and calls (speech) keep answering: a
    // take-over pauses only its computer use.
    let thinking_access = anthropic_gateway::brain::BrainAccess {
        brains: brains.clone(),
        rollout: brain_rollout.clone(),
        admission: admission.clone(),
        credit_pauses: credit_pauses.clone(),
    };
    let speech = Arc::new(speech_gateway::SpeechGateway::new(
        thinking_access.clone(),
        recorder.clone(),
        speech_gateway::LiveKitKeys {
            api_key: config.livekit_api_key.as_ref(),
            api_secret: config.livekit_api_secret.as_ref(),
        },
        speech_gateway::LIVEKIT_INFERENCE_URL,
        speech_gateway::DEEPGRAM_MODELS_URL,
    )?);
    // The routes that drive the computer wait while a person drives it.
    let brain_access = anthropic_gateway::brain::BrainAccess {
        brains: computer_brains,
        rollout: brain_rollout.clone(),
        admission: admission.clone(),
        credit_pauses: credit_pauses.clone(),
    };
    let capsolver = captcha_gateway::Capsolver::new(
        config.capsolver_api_key.as_ref(),
        service_urls::CapsolverApiUrl::new()?.as_str(),
    )?;
    // CAPTCHA solves, Fireworks slot releases and brain answers still being
    // read for their usage outlive their requests; shutdown waits for them.
    let brain_tasks = tokio_util::task::TaskTracker::new();
    let run_limits = solver_runs::RunLimits::default();
    let solver_runs = Arc::new(solver_runs::pg::PgSolverRuns::new(pool.clone(), run_limits));
    // The residential proxy pool agent teammates' browsers lease from, and
    // its round on every replica, drained at shutdown.
    let browser_proxies = Arc::new(browser_proxies::service(
        &pool,
        macro_kms::AwsKms::new(&aws_config),
        &config,
    )?);
    let captcha = captcha_gateway::CaptchaGateway::new(
        brain_access.clone(),
        capsolver,
        // An Enterprise solve goes through the agent's own residential exit.
        Arc::new(captcha_gateway::PoolExits(Arc::clone(&browser_proxies))),
        recorder.clone(),
        captcha_gateway::Ledgers {
            runs: solver_runs.clone(),
            solves: solver_runs.clone(),
            recognitions: solver_runs.clone(),
            run_limits,
            solve_limits: captcha_gateway::SolveLimits::default(),
            tasks: brain_tasks.clone(),
        },
    );
    // Teammates' wakes, stamped by every brain gateway on each brain call.
    let teammate_wakes = teammates::wakes(pool.clone());
    let brain_wakes: Arc<dyn brain_gateway_core::ports::WakeStamps> =
        Arc::new(brain_gateways::LedgerWakes(teammate_wakes.clone()));
    let openai_brain = brain_gateway_inbound::axum_router::openai_router(
        brain_gateway_core::service::BrainGateway::new(
            brain_gateway_outbound::openai::OpenaiWire::new(
                brain_gateway_outbound::openai::OPENAI_API_URL,
                config.openai_api_key.as_ref(),
            )?,
            brain_gateways::AccessCallers(thinking_access.clone()),
            Arc::new(brain_gateways::ScreenNoticeSource(Arc::clone(&screens))),
            recorder.clone(),
            brain_wakes.clone(),
            brain_tasks.clone(),
        ),
    );
    // Gemini 4 Neon only where its dedicated key is set, like the in-process
    // agent, and only to Google's own host.
    let gemini_4_host = service_urls::GoogleGenerativeAiApiUrl::dev();
    let google_brain = brain_gateway_inbound::axum_router::google_router(
        brain_gateway_core::service::BrainGateway::new(
            brain_gateway_outbound::google::GoogleWire::new(
                service_urls::GoogleGenerativeAiApiUrl::new()?.as_str(),
                config.google_generative_ai_api_key.as_ref(),
                config
                    .gemini_4_api_key()
                    .map(|key| (gemini_4_host.as_str(), key)),
            )?,
            brain_gateways::AccessCallers(thinking_access.clone()),
            Arc::new(brain_gateways::ScreenNoticeSource(Arc::clone(&screens))),
            recorder.clone(),
            brain_wakes.clone(),
            brain_tasks.clone(),
        ),
    );
    let fireworks = fireworks_gateway::FireworksGateway::new(
        brain_access,
        recorder.clone(),
        solver_runs,
        fireworks_gateway::FIREWORKS_API_URL,
        config.firework_api_key.as_ref(),
        brain_tasks.clone(),
    )?;
    // Teammates' work log, with a worker that logs take-overs.
    let teammate_teams = teammates::HarnessTeams::new(pool.clone(), Arc::clone(&entity_access));
    let teammate_work_log = teammates::work_log(
        pool.clone(),
        Arc::clone(&entity_access),
        teammate_teams.clone(),
    );
    teammates::spawn_worker(
        teammates::TakeOverSync {
            work_log: Arc::clone(&teammate_work_log),
            screens: computer_screen_outbound::pg::PgScreenRepo::new(pool.clone()),
            teams: teammate_teams.clone(),
            clock: teammate_billing_core::ports::SystemClock,
        },
        &computer_tasks,
        service_shutdown.clone(),
    );
    // Agent computers' guest daemons: their credential claim and socket.
    let guest_service = Arc::new(hosted_runtimes_core::guest::GuestService::new(guest_store));
    let guest_sockets = Arc::new(computers::guest::GuestSockets::new(
        hosted_runtimes_core::guest::HarnessReplica::from_uuid(replica.as_uuid()),
    ));
    computers::guest::spawn_renewal(
        Arc::clone(&guest_service),
        Arc::clone(&guest_sockets),
        &computer_tasks,
        service_shutdown.clone(),
    );
    let forward_guest_command: runtime_commands::ForwardGuestCommandTo = {
        let sockets = Arc::clone(&guest_sockets);
        let commands = Arc::clone(&guest_commands);
        Arc::new(move |request| {
            let sockets = Arc::clone(&sockets);
            let commands = Arc::clone(&commands);
            Box::pin(async move {
                computers::guest::forward_command(&sockets, &commands, request).await;
            })
        })
    };
    // The runtime a guest with none installs, where this service drives a fleet.
    let guest_desired_runtime = match &computer_operator {
        Some(operator) => {
            Some(computers::desired_runtime(&config, &pool, Arc::clone(operator)).await)
        }
        None => None,
    };
    let guest_routes = computers::guest::router(computers::guest::GuestRoutes {
        guests: guest_service,
        commands: Arc::clone(&guest_commands),
        sockets: Arc::clone(&guest_sockets),
        claims: Arc::default(),
        dials: Arc::default(),
        timings: computers::guest::GuestTimings::default(),
        presence: computer_operator
            .clone()
            .map(|operator| operator as Arc<dyn computers::guest::GuestPresenceEvents>),
        desired_runtime: guest_desired_runtime.clone(),
        harness_of: computer_operator
            .is_some()
            .then(|| computers::harness_of(&pool)),
        browser_network: Some(
            Arc::new(computers::guest::PoolBrowserNetwork::new(Arc::clone(
                &browser_proxies,
            ))) as Arc<dyn computers::guest::GuestBrowserNetwork>,
        ),
        browser_rhythm: computers::guest::browser::BrowserRhythm::default(),
    });
    // The pool's round on every replica, drained at shutdown.
    let browser_proxy_tasks = tokio_util::task::TaskTracker::new();
    browser_proxies::spawn_rounds(
        Arc::clone(&browser_proxies),
        &browser_proxy_tasks,
        service_shutdown.clone(),
    );
    let teammate_routes = teammates::router(teammates::TeammateRoutes {
        wakes: Arc::clone(&teammate_wakes),
        work_log: Arc::clone(&teammate_work_log),
        credit_pauses: Arc::clone(&credit_pauses),
        brains: brains.clone(),
        rollout: brain_rollout.clone(),
    });
    let anthropic_gateway = anthropic_gateway::router(
        anthropic_gateway::GatewayState::new(
            Arc::new(session_repo.clone()),
            PgHarnessRepo::new(pool.clone()),
            admission.clone(),
            recorder.clone(),
            anthropic_gateway::ANTHROPIC_API_URL,
            &config.anthropic_api_key,
        )?
        .with_brains(anthropic_gateway::AnthropicBrains {
            authenticator: brains,
            rollout: brain_rollout,
            wakes: teammate_wakes,
            tasks: brain_tasks.clone(),
            credit_pauses,
        })
        .with_screen_notices(Arc::clone(&screens)),
    )
    .merge(teammate_routes)
    .merge(speech_gateway::router(speech.clone()))
    .merge(captcha_gateway::router(captcha))
    .merge(fireworks_gateway::router(fireworks))
    .merge(openai_brain)
    .merge(google_brain)
    .merge(brain_status::router(brain_status));
    let sign_in_ahead = Arc::new(std::sync::OnceLock::new());
    let runtimes = RuntimeRegistry::with_presence(
        Arc::new(computers::ComputerPresence::new(
            Arc::new(PgHarnessPresence::new(pool.clone(), replica)),
            computer_operator.clone(),
            pool.clone(),
            Arc::clone(&sign_in_ahead),
            computer_tasks.clone(),
        )),
        live_sessions,
    );
    let harnessd: computers::HostedHarnessd = computers::harnessd::Harnessd::new(
        match &computer_operator {
            Some(operator) => Arc::new(computers::FleetTransport::new(Arc::clone(operator))),
            None => Arc::new(computers::harnessd::NoFleet),
        },
        Arc::new(computers::harnessd::PgComputerLocks::new(&pool)),
        Arc::new(computers::harness_service(&pool)),
    );
    if let Some(operator) = &computer_operator {
        // Only fails if set twice, which this one startup never does.
        let _ = sign_in_ahead.set(Arc::new(computers::sign_in_ahead::SignInAhead {
            harnessd: harnessd.clone(),
            operator: Arc::clone(operator),
        }));
        computers::spawn_loops(
            Arc::clone(operator),
            computers::ClaudeSignInWatch {
                sign_ins: hosted_runtimes_outbound::pg_sign_ins::PgClaudeSignIns::new(pool.clone()),
                notices: computers::claude_expiry::IngressClaudeSignInNotices::new(
                    Arc::clone(&notifications),
                    teams_outbound::team_repo::TeamRepositoryImpl::new(pool.clone()),
                ),
                harnessd: harnessd.clone(),
            },
            computers::Rollouts {
                release: computers::release_rollout(&config, &pool).await?,
                images: computers::image_convergence(&config, &pool).await,
            },
            hosted_runtimes_outbound::pg::PgEffectSignals::listen(
                pool.clone(),
                &computer_tasks,
                service_shutdown.clone(),
            )
            .await,
            hosted_runtimes_outbound::pg::PgGuests::new(pool.clone()),
            &computer_tasks,
            service_shutdown.clone(),
        );
    }
    let presence_runtimes = Arc::clone(&runtimes);
    // Read once, here, rather than at every session this deployment opens: a
    // URL that names no repository is a misconfiguration of the deployment,
    // and refusing it at startup is the difference between one loud failure
    // and every session failing to open.
    let repo_url = SessionRepository::parse(&config.harness_repo_url).with_context(|| {
        format!(
            "HARNESS_REPO_URL does not name a github repository: {}",
            config.harness_repo_url
        )
    })?;
    let defaults = HarnessDefaults::new(SessionDefaults {
        bot_id,
        model: config.harness_model.clone(),
        harness: config.harness_slug.clone(),
        repo_url: Some(repo_url.clone()),
    })
    .with_bot(
        inmem_bot,
        SessionDefaults {
            bot_id: inmem_bot,
            model: config.inmem_model.clone(),
            harness: config.inmem_harness_slug.clone(),
            // Stamped but unused: the in-process agent has no
            // workspace to clone anything into.
            repo_url: Some(repo_url.clone()),
        },
    )
    .with_bot(
        bot_id::CURSOR_BOT_ID,
        SessionDefaults {
            bot_id: bot_id::CURSOR_BOT_ID,
            model: config.harness_model.clone(),
            harness: "cursor".into(),
            repo_url: Some(repo_url),
        },
    )
    .with_bot(
        bot_id::CODEX_BOT_ID,
        SessionDefaults {
            bot_id: bot_id::CODEX_BOT_ID,
            model: String::new(),
            harness: "codex-cloud".into(),
            // A Codex cloud session works in whatever repository its cloud
            // environment holds, and records it on the row once that
            // environment resolves. Nothing to seed it with here, and this
            // deployment's own repository would be the wrong guess.
            repo_url: None,
        },
    )
    // Sessions nothing names a bot for (the create menu's) run in-process;
    // explicitly selected coding agents keep their configured runtimes.
    .with_managed_bot(inmem_bot);

    // The open path authorizes explicit repositories against the same listing
    // the repository route below serves, so what the app offers is exactly
    // what a session may select.
    let open_repositories = Arc::clone(&reachable_repositories);
    // Kept back from the move below so the drain announcement has something
    // to speak through: it is the same service instance the harness routes
    // commands with, and a clone shares its replica identity.
    let draining_sessions = sessions.clone();
    // Reviews announce each save in their session's log.
    let review_log = sessions.clone();
    let conversation_turns = Arc::new(
        agent_harness_outbound::conversation_turns::PgConversationTurnStore::new(pool.clone()),
    );
    let conversations_service = Arc::new(
        agent_harness_core::conversations::AgentConversationsService::new(
            PgChannelsRepo::new(pool.clone()),
            bots_core::service::BotServiceImpl::new(
                PgBotsRepo::new(pool.clone()),
                macro_event_broker_core::NoopMacroEventBroker,
                computers::harness_service(&pool),
            ),
            PgBotsRepo::new(pool.clone()),
            session_repo.clone(),
        )
        .with_turns(conversation_turns.clone()),
    );
    let session_actors = sessions.clone();
    let harness = Arc::new(
        AgentHarnessService::new(
            Some(conversations_service.clone()),
            sessions,
            containers,
            announcer,
            computers::wake::WakingConnections::new(
                HarnessKeyedConnections::new(
                    PgHarnessBindings::new(pool.clone()),
                    Arc::clone(&runtimes),
                ),
                computer_operator.clone(),
            ),
            prompt_context,
            prompt_composer,
            EgressProvisioner::new(Arc::clone(&connectors_service), egress_base_url)
                .with_external_base_url(config.external_egress_base_url.clone()),
            agent_harness_outbound::forward::RpcCommandForwarder::new(
                replica,
                Some(internal_rpc_address.socket_addr()),
                agent_harness_outbound::forward::PgPeerResolver::new(pool.clone()),
                internal_rpc_credentials.clone(),
                peer_spiffe_identity,
                peer_address_policy,
            )
            .with_legacy_fallback(RedisCommandForwarder::new(redis.clone())),
            PgPermissionPolicySource::new(PgBotsRepo::new(pool.clone())),
            PgCodingAgentSource::new(PgBotsRepo::new(pool.clone())),
            defaults,
            // A turn that ends, stops, or is deleted leaves no one waiting on
            // its held tool calls.
            ReleaseHeldCallsOnTurnEnd::new(
                Arc::clone(&lifecycle_publisher),
                Arc::clone(&tool_approvals),
            ),
            pending_commands,
            // Finished and asking reach people through the same
            // notification ingress channel messages use.
            IngressAgentSessionNotifier::new(Arc::clone(&notifications)),
        )
        .with_external_replies(Arc::new(
            agent_harness_outbound::external_replies::PgExternalReplyStore::new(pool.clone()),
        ))
        .with_notifications(Arc::new(
            agent_session_outbound::notifications::PgNotificationStore(pool.clone()),
        ))
        // Activates sibling completion batching (10s SiblingWakeHold)
        // automatically whenever a session delegates subagents under
        // `subagent-orchestrator`; Flag-OFF sessions delegate zero children
        // and hit the lock-free `None` fast-path with zero behavior change.
        .with_sibling_wakes(Some(Arc::clone(&subagent_turns)))
        .with_review_origins(Arc::new(code_mode::review_origins::StoredReviewOrigins(
            Arc::new(agent_code_mode_outbound::reviews::PgReviewStore(
                pool.clone(),
                Arc::new(agent_session_outbound::notifications::PgNotificationStore(
                    pool.clone(),
                )),
            )),
        )))
        .with_conversation_turns(conversation_turns)
        .with_worker_idle_timeout(config.agent_session_idle_timeout()?)
        // Kill switch for retrying idle releases that kept their session.
        .with_idle_release_flags(feature_flags.clone())
        .with_session_funding(session_funding.clone())
        .with_fanout(Arc::new(
            agent_harness_outbound::fanout_slots::PgFanoutSlots::new(
                pool.clone(),
                agent_harness_core::fanout::MAX_LIVE_FANOUT,
            ),
        ))
        .with_repositories(open_repositories)
        .with_warm_sessions(Arc::new(session_repo.clone()), tool_catalog),
    );
    let internal_rpc_draining = tokio_util::sync::CancellationToken::new();
    let internal_rpc_server = internal_rpc::InternalRpcServer::start(
        internal_rpc_listener,
        &internal_rpc_credentials,
        Arc::new(internal_rpc::CommandForwardingServer::new(
            replica,
            draining_sessions.clone(),
            {
                let runtimes = Arc::clone(&runtimes);
                Arc::new(move |harness| runtimes.is_connected(harness))
            },
            Arc::clone(&harness),
            internal_rpc_draining.clone(),
        )),
        internal_rpc_draining,
    )
    .await?;
    // Publish this replica's mTLS gRPC address immediately after starting the
    // listener, before any claim, HTTP traffic, or readiness probe can run.
    let replica_rpc_address = internal_rpc_address.to_replica_address();
    session_repo
        .heartbeat(replica, Some(&replica_rpc_address))
        .await
        .context("failed to publish initial harness replica heartbeat")?;
    let reviews = agent_code_mode_core::reviews::ReviewService::new(
        Arc::new(agent_code_mode_outbound::reviews::PgReviewStore(
            pool.clone(),
            Arc::new(agent_session_outbound::notifications::PgNotificationStore(
                pool.clone(),
            )),
        )),
        Arc::new(agent_code_mode_outbound::postgres::PgExecutionStore::new(
            pool.clone(),
        )),
        Arc::new(code_mode::reviews::Actions {
            sessions: session_repo.clone(),
            log: review_log,
            harness: harness.clone(),
            context: tool_context.clone(),
            tools: agent_tools::code_mode_tools(),
            crm_deletions: Arc::new(code_mode::reviews::crm_deletion::CrmDeletions {
                removals: crm_core::mailbox_removal::service::MailboxRemovalService::new(
                    crm_outbound::companies_repo::CompaniesRepositoryImpl::new(pool.clone()),
                )
                .with_record_changes(Arc::new(
                    soup_realtime_outbound::crm_records::SoupCrmRecordChanges::new(
                        Arc::new(soup_realtime_core::service::SoupRealtimeServiceImpl::new(
                            soup_realtime_outbound::entity_access::EntityAccessExpander::new(
                                (*entity_access).clone(),
                            ),
                            soup_realtime_outbound::kafka_publisher::KafkaSoupRealtimePublisher::new(
                                broker.clone(),
                            ),
                        )),
                        Arc::new(soup_realtime_outbound::entity_access::EntityAccessExpander::new(
                            (*entity_access).clone(),
                        )),
                        crm_change_tasks.clone(),
                    ),
                )),
                access: (*entity_access).clone(),
                flags: feature_flags.clone().ok_or_else(|| {
                    anyhow::anyhow!("CRM deletion reviews need the feature flag client")
                })?,
            }),
        }),
    );
    reviews_cell
        .set(reviews.clone())
        .map_err(|_| anyhow::anyhow!("Review service was initialized twice"))?;
    let bots_directory = Arc::new(PgBotDirectory::new(
        PgBotsRepo::new(pool.clone()),
        computers::harness_service(&pool),
        PgHarnessRepo::new(pool.clone()),
        bots_core::service::BotServiceImpl::new(
            PgBotsRepo::new(pool.clone()),
            broker.clone(),
            computers::harness_service(&pool),
        ),
        redis.clone(),
    ));
    let routine_sessions = Arc::new(agent_session_core::routines::RoutineSessionsService::new(
        (*bots_directory).clone(),
        (*harness).clone(),
        external_session_requests::BrokerExternalSessionRequests::new(
            broker.clone(),
            session_repo.clone(),
            PgHarnessRepo::new(pool.clone()),
        ),
        draining_sessions.clone(),
        (*harness).clone(),
        routine_sessions::RoutineConnectedApps::new(Arc::clone(&connectors_service)),
    ));
    let coding_agent_service = Arc::new(
        agent_session_core::coding_agents::CodingAgentServiceImpl::new(
            coding_agents::AvailableCodingAgents::new(
                bots_core::service::BotServiceImpl::new(
                    PgBotsRepo::new(pool.clone()),
                    broker.clone(),
                    computers::harness_service(&pool),
                ),
                PgHarnessRepo::new(pool.clone()),
                pool.clone(),
                codex_connections,
            ),
            Arc::clone(&routine_sessions),
            session_repo.clone(),
        ),
    );
    late_bound_coding_agents
        .bind(
            Arc::new(coding_agents::BoundedCodingAgentService::new(Arc::clone(
                &coding_agent_service,
            ))),
            Arc::new(coding_agents::InProcessSessionActions::new(
                Arc::clone(&entity_access),
                draining_sessions.clone(),
                Arc::clone(&harness),
            )),
        )
        .map_err(|error| anyhow::anyhow!("{error}"))?;
    let reattaching = Arc::clone(&harness);
    tokio::spawn(async move {
        while let Some(live) = live_session_reports.recv().await {
            let harness = Arc::clone(&reattaching);
            tokio::spawn(async move {
                harness
                    .reattach_live_sessions(live.harness, live.acp_sessions, live.span)
                    .await;
            });
        }
    });
    let warm_cleanup = Arc::clone(&harness);
    let session_visibility_repo = session_repo.clone();
    tokio::spawn(async move {
        let mut ticks = tokio::time::interval(std::time::Duration::from_secs(60));
        loop {
            ticks.tick().await;
            warm_cleanup.reap_warm_sessions().await;
            if let Err(error) = session_list_policy
                .reconcile(&session_visibility_repo)
                .await
            {
                tracing::warn!(?error, "could not reconcile agent DM session visibility");
            }
        }
    });
    let model_probe_timeout = std::time::Duration::from_secs(10);
    let macrod_models =
        MacrodModels::new(Arc::clone(&runtimes), redis.clone(), model_probe_timeout);

    // Capture only the session's linked GitHub pull request, for every harness.
    let changes_extractor = PullRequestChanges::new(GithubPullRequestChangesetStore::new(
        GithubPullRequestDiffClient::new(InstallationTokenService::new(
            InstallationTokenConfig {
                client_id: config.github_sync_app_client_id.clone(),
                private_key_pem: config.github_sync_app_pem_secret_key.as_ref().to_owned(),
            },
            PgGithubSyncRepo::new(pool.clone()),
            GithubSyncClientImpl::default(),
        )),
        PgGithubPullRequestRepo::new(pool.clone()),
        S3GithubPullRequestPatchStore::new(
            macro_aws_config::s3_client().await,
            config.github_pull_request_patch_bucket.clone(),
        ),
    ));
    let changes = AgentChangesService::new(
        session_repo.clone(),
        changes_extractor,
        PgChangesetRepo::new(pool.clone()),
        S3ChangesetBlobStore::new(
            macro_aws_config::s3_client().await,
            config.agent_session_changes_bucket.clone(),
        ),
        ConnectionGatewayAgentSessionRealtime::new(
            connection_gateway.clone(),
            session_repo.clone(),
        ),
    );

    // Close the loop: turn ends observed by the session actors drain the
    // harness's prompt queue and capture what the turn changed, and a
    // runtime closed on purpose archives its session when its owner opted in.
    let auto_archive_tasks = tokio_util::task::TaskTracker::new();
    // While a turn runs tool calls, Nemotron words them as one live status
    // line for the session's viewers, throttled per turn.
    let activity_summary_tasks = tokio_util::task::TaskTracker::new();
    let activity_summaries = agent_session_core::activity_summary::ActivitySummaries::new(
        session_repo.clone(),
        ConnectionGatewayAgentSessionRealtime::new(
            connection_gateway.clone(),
            session_audience.clone(),
        ),
        agent_session_outbound::activity_summarizer::NemotronActivitySummarizer::new(
            recorder.clone(),
        ),
        admission.clone(),
        feature_flags.clone(),
        activity_summary_tasks.clone(),
        service_shutdown.child_token(),
    );
    turn_observer.bind((
        harness.clone(),
        (
            Arc::clone(&subagent_turns),
            (
                CaptureOnTurnEnd::new(changes.clone()),
                (
                    agent_harness_core::runtime_closed::ArchiveOnRuntimeClosed::new(
                        runtime_close_archive,
                        auto_archive_tasks.clone(),
                    ),
                    activity_summaries,
                ),
            ),
        ),
    ));
    held_tool_calls.bind(harness.clone());
    let runtime_command_models = macrod_models.clone();
    let runtime_command_redis = redis.clone();
    let runtime_command_harness = harness.clone();
    let runtime_command_runtimes = Arc::clone(&runtimes);
    let runtime_command_guest_sockets = Arc::clone(&guest_sockets);
    let runtime_command_guest_commands = Arc::clone(&guest_commands);
    let runtime_command_desired_runtime = guest_desired_runtime.clone();
    // The replica holding an agent computer's guest socket issues its
    // agent's environment; the hand-off on the runtime bus carries none. The authentication
    // service checks its own internal key, not ours. Only a deployment that
    // drives a fleet hands agents over, so nothing here can fail startup
    // without one.
    let runtime_command_agents: Option<
        Arc<dyn hosted_runtimes_core::agent::AgentEnrollmentSource>,
    > = match &computer_operator {
        Some(_) => Some(Arc::new(computers::agent_enrollment::AuthAgentEnrollment(
            auth_rpc_client.clone(),
        ))),
        None => None,
    };
    let (runtime_commands_ready, mut runtime_commands_readiness) =
        tokio::sync::watch::channel(false);
    // Outside the retry: a resubscription must not forget what was issued.
    let runtime_command_issued = Arc::new(runtime_commands::IssuedAgents::default());
    let runtime_commands = tokio::spawn(async move {
        let result = Retry::start(
            FixedInterval::new(std::time::Duration::from_secs(1))
                .take(RUNTIME_COMMAND_CONSUMER_ATTEMPTS - 1),
            || {
                runtime_commands_ready.send_replace(false);
                consume_runtime_commands(
                    runtime_command_redis.clone(),
                    replica,
                    {
                        let runtimes = Arc::clone(&runtime_command_runtimes);
                        Arc::new(move |harness| runtimes.is_connected(harness))
                    },
                    runtime_command_harness.clone(),
                    runtime_commands_ready.clone(),
                    runtime_command_models.clone(),
                    runtime_commands::ComputerBusHandlers {
                        deliver_agent: {
                        let sockets = Arc::clone(&runtime_command_guest_sockets);
                        let commands = Arc::clone(&runtime_command_guest_commands);
                        let desired = runtime_command_desired_runtime.clone();
                        let agents = runtime_command_agents.clone();
                        let issued = Arc::clone(&runtime_command_issued);
                        let answers = runtime_command_redis.clone();
                        Arc::new(move |request| {
                            let Some(agents) = agents.clone() else {
                                tracing::warn!(computer_id = %request.deliver_agent_computer,
                                    "an agent hand-off reached a deployment without a fleet; ignoring it");
                                return Box::pin(async {});
                            };
                            let connection_of: runtime_commands::GuestConnectionOf = {
                                let sockets = Arc::clone(&sockets);
                                Arc::new(move |computer| sockets.connection_of(computer))
                            };
                            // The guest installs its first runtime before its
                            // agent's environment, so the agent starts on it.
                            let send: runtime_commands::SendAgent = {
                                let sockets = Arc::clone(&sockets);
                                let commands = Arc::clone(&commands);
                                let desired = desired.clone();
                                Arc::new(move |computer, enrollment| {
                                    let sockets = Arc::clone(&sockets);
                                    let commands = Arc::clone(&commands);
                                    let desired = desired.clone();
                                    Box::pin(async move {
                                        let Some(runtime) = sockets.runtime_of(computer) else {
                                            return false;
                                        };
                                        computers::guest::ensure_runtime(
                                            &commands,
                                            computer,
                                            &runtime,
                                            desired.as_ref(),
                                        )
                                        .await
                                            && computers::guest::deliver_agent(
                                                &commands,
                                                computer,
                                                &enrollment,
                                            )
                                            .await
                                    })
                                })
                            };
                            let redelivery = request.redelivery;
                            let delivering = runtime_commands::deliver_agent_to_guest(
                                request,
                                agents,
                                Arc::clone(&issued),
                                connection_of,
                                send,
                            );
                            let answers = answers.clone();
                            Box::pin(async move {
                                let delivered = delivering.await;
                                // Only the replica holding the socket answers
                                // an operator's redelivery.
                                if let (Some(id), Some(delivered)) = (redelivery, delivered) {
                                    runtime_commands::answer_redelivery(&answers, id, delivered)
                                        .await
                                        .inspect_err(|error| {
                                            tracing::warn!(error = ?error, "could not answer an agent redelivery");
                                        })
                                        .ok();
                                }
                            })
                        })
                        },
                        forward_guest_command: Arc::clone(&forward_guest_command),
                    },
                )
            },
        )
        .await;
        if let Err(error) = result {
            tracing::error!(
                error = ?error,
                "runtime command Redis consumer stopped after five attempts"
            );
        }
    });
    tokio::time::timeout(
        std::time::Duration::from_secs(30),
        runtime_commands_readiness.wait_for(|ready| *ready),
    )
    .await
    .context("timed out subscribing to the runtime command bus")?
    .context("runtime command bus stopped before subscribing")?;

    // The complete session API is served from this process because it owns the
    // live sessions. Spawned rather than awaited: the Kafka loop below owns the
    // main task, and both run until shutdown.
    let authorization_service = MacroAuthorizationServiceImpl::new(
        MacroAuthJwtValidator::new(
            JwtValidationArgs::new_with_secret_manager(config.environment, &secrets).await?,
        ),
        InternalAuthConfig {
            api_key: config.internal_api_key.clone(),
            default_user_id: None,
        },
        PgBotAuthorizer::new(PgBotAuthorizationRepo::new(pool.clone())),
        PgUserApiKeyAuthorizer::new(PgUserApiKeyAuthorizationRepo::new(pool.clone())),
    )
    .with_harness_authorizer(PgHarnessAuthorizer::new(PgHarnessAuthorizationRepo::new(
        pool.clone(),
    )));
    let capabilities = agent_harness_inbound::capability_discovery::agent_capabilities_router(
        agent_harness_inbound::capability_discovery::AgentCapabilitiesRouterState::new(
            Arc::new(
                agent_harness_core::capability_discovery::AgentCapabilitiesServiceImpl::new(
                    VisibleHarnessAccess::new(computers::harness_service(&pool)),
                    InMemoryModels::new(
                        Some(Arc::clone(&inmem_model_engine)),
                        config.inmem_model.clone(),
                        Arc::clone(&inmem_model_access),
                    ),
                    CursorModels::new(cursor_keys.clone(), cursor_api_base_url()),
                    macrod_models.clone(),
                    model_probe_timeout,
                ),
            ),
            MacroAuthorizationState::new(Arc::new(authorization_service.clone())),
        ),
    );
    let model_service = Arc::new(AgentModelsServiceImpl::new(
        VisibleHarnessAccess::new(computers::harness_service(&pool)),
        InMemoryModels::new(
            Some(inmem_model_engine),
            config.inmem_model.clone(),
            inmem_model_access,
        ),
        CursorModels::new(cursor_keys, cursor_api_base_url()),
        macrod_models,
        PgKnownModels::new(pool.clone()),
        model_probe_timeout,
    ));
    let model_state = AgentModelsRouterState::new(
        model_service,
        MacroAuthorizationState::new(Arc::new(authorization_service.clone())),
    );
    let read_state = AgentSessionRouterState::new(
        AgentSessionServiceImpl::new(
            session_repo.clone(),
            FoldedMessageService::new(session_repo.clone()),
            SessionListRealtime::new(
                ConnectionGatewayAgentSessionRealtime::new(
                    connection_gateway.clone(),
                    session_audience.clone(),
                ),
                session_list_signal.clone(),
                session_list_tasks.clone(),
            ),
            NoOpAgentSessionNameGenerator,
            Arc::new(NoOpTurnObserver),
            lifecycle_publisher,
            ReplicaId::mint(),
        )
        .with_view_access(Arc::new(
            agent_session_core::audience::EntityAccessSessionView::new((*entity_access).clone()),
        )),
        entity_access.clone(),
        MacroAuthorizationState::new(Arc::new(authorization_service.clone())),
    );
    let changes_state = AgentChangesRouterState::new(
        changes,
        entity_access.clone(),
        MacroAuthorizationState::new(Arc::new(authorization_service.clone())),
    );
    let control_state = AgentSessionControlState::new(
        harness.clone(),
        entity_access.clone(),
        MacroAuthorizationState::new(Arc::new(authorization_service.clone())),
    );
    let notification_service = Arc::new(agent_session_core::notifications::NotificationService(
        Arc::new(agent_session_outbound::notifications::PgNotificationStore(
            pool.clone(),
        )),
    ));
    // Delegating sessions' subagent runs: hidden child sessions acting as the
    // delegating session's agent, opened and prompted like any unattended run.
    subagent_runs.bind(Arc::new(
        agent_session_core::subagent_runs::SubagentRunService::new(
            agent_session_core::routines::RoutineSessionsService::new(
                (*bots_directory).clone(),
                (*harness).clone(),
                external_session_requests::BrokerExternalSessionRequests::new(
                    broker.clone(),
                    session_repo.clone(),
                    PgHarnessRepo::new(pool.clone()),
                ),
                draining_sessions.clone(),
                (*harness).clone(),
                routine_sessions::RoutineConnectedApps::new(Arc::clone(&connectors_service)),
            ),
            session_repo.clone(),
            subagent_turns,
            agent_session_core::subagent_runs::SubagentModels {
                flash: agent_inmem_core::models::resolve(agent_inmem_core::models::AUTO_MODEL)
                    .to_owned(),
                hydrogen: agent_inmem_core::models::resolve(agent_inmem_core::models::AUTO_MODEL)
                    .to_owned(),
                neon: if config.gemini_4_api_key().is_some() {
                    agent_loop::GEMINI_4_NEON.to_owned()
                } else {
                    agent_inmem_core::models::resolve(agent_inmem_core::models::AUTO_MODEL)
                        .to_owned()
                },
                smart: agent_inmem_core::auto_model::HIGH_MODEL.to_owned(),
            },
        )
        .with_agent_key_models(Arc::new(subagent_key_models::FundingKeyModels(
            session_funding,
        )))
        .with_notifications(Arc::clone(&notification_service))
        .with_durable_wakes(true)
        .with_wake_trigger(harness.clone()),
    ));
    let subagents_router = agent_session_inbound::axum_router::subagents::router(
        agent_session_inbound::axum_router::subagents::SubagentRunsRouterState::new(
            subagent_runs,
            entity_access.clone(),
            MacroAuthorizationState::new(Arc::new(authorization_service.clone())),
        )
        .with_feature_gate(Arc::new(ExperimentSubagentGate(Arc::clone(
            &experiment_resolver,
        )))),
    );
    let create_state = CreateSessionState::new(
        harness.clone(),
        bots_directory,
        Arc::new(
            external_session_requests::BrokerExternalSessionRequests::new(
                broker.clone(),
                session_repo.clone(),
                PgHarnessRepo::new(pool.clone()),
            ),
        ),
        harness.clone(),
        MacroAuthorizationState::new(Arc::new(authorization_service.clone())),
        non_user_owners,
    );
    let (http_listening, http_ready) = tokio::sync::watch::channel(false);
    let scheduling_runtime = scheduling::build(
        scheduling::config::Config::from_env()?,
        pool.clone(),
        routine_code,
        http_ready,
        Arc::clone(&notifications),
        Arc::clone(&dss_rpc_client),
        Arc::clone(&connectors_service),
        owner_zones,
        routine_sessions,
        auth_rpc_client.clone(),
        email_rpc_client.clone(),
    )
    .await?;
    late_bound_routines
        .bind(Arc::clone(&scheduling_runtime.routine_service))
        .map_err(|error| anyhow::anyhow!("{error}"))?;
    let scheduling_router = scheduling_runtime.router.clone();
    let coding_agents = coding_agents::router(
        coding_agent_service,
        MacroAuthorizationState::new(Arc::new(authorization_service.clone())),
    );
    let computer_claude = computers::claude::router(
        harnessd.clone(),
        Arc::new(computers::harness_service(&pool)),
        MacroAuthorizationState::new(Arc::new(authorization_service.clone())),
        feature_flags
            .clone()
            .map(hosted_runtimes_core::rollout::ComputerRollout::new)
            .unwrap_or_default()
            .with_allowlist(config.computer_rollout_allowlist()?),
        hosted_runtimes_core::models::FleetAttachment::from_operator_present(
            computer_operator.is_some(),
        ),
        &computer_tasks,
    );
    let voices = voice_gateway::router(voice_gateway::VoiceState {
        voices: Arc::new(team_agents_core::voice::Voices::new(
            speech_gateway::VoiceCatalog(Arc::clone(&speech)),
            feature_flags.clone(),
            agent_credentials::rollout::PgAgentCreators::new(pool.clone()),
        )),
        access: entity_access.clone(),
        authorization: MacroAuthorizationState::new(Arc::new(authorization_service.clone())),
    });
    let proxy_admin = Arc::clone(&browser_proxies);
    let browser_network = browser_proxies::router(
        browser_proxies,
        entity_access.clone(),
        MacroAuthorizationState::new(Arc::new(authorization_service.clone())),
    );
    let runtime_operations = runtime_operations::router(
        &config,
        &pool,
        computer_operator.clone(),
        proxy_admin,
        entity_access.clone(),
        MacroAuthorizationState::new(Arc::new(authorization_service.clone())),
        runtime_operations::RpcClients {
            auth: auth_rpc_client,
            email: email_rpc_client,
        },
    )
    .await?;
    let gateway_state = RuntimeGatewayState::new(
        Arc::clone(&runtimes),
        MacroAuthorizationState::new(Arc::new(authorization_service.clone())),
        agent_runtime_protocol_outbound::websocket::connect_socket,
    );
    // Served to the app by `POST /agent-mode-choice` for the composer's Auto mode.
    let mode_classifier = match (
        config.cloudflare_account_id.value(),
        config.cloudflare_api_token.value(),
    ) {
        (Some(account_id), Some(token)) => Some(jev_classifier_core::JevClassifier::new(
            jev_classifier_outbound::SystemOneJev::clef_flash(account_id, token)
                .context("failed to configure Clef Flash")?,
            recorder.clone(),
        )),
        _ => None,
    };
    // Auto mode is limited to users with `enable-composer-auto-mode`.
    let mode_flags = Some(
        feature_flags_outbound::FeatureFlagsClient::new(
            &flag_settings,
            config.posthog_api_key.as_ref(),
            std::time::Duration::from_secs(3),
        )
        .map_err(|error| anyhow::anyhow!("invalid feature flag configuration: {error}"))?,
    );
    let mode_choice = agent_harness_inbound::mode_choice::agent_mode_choice_router(
        agent_harness_inbound::mode_choice::AgentModeChoiceRouterState::new(
            Arc::new(agent_harness_core::mode_choice::ModeChoiceServiceImpl::new(
                mode_classifier,
                mode_flags,
                admission.clone(),
            )),
            MacroAuthorizationState::new(Arc::new(authorization_service.clone())),
        ),
    );
    // Served to the app by `GET /agent-repositories`; see `open_repositories`.
    let repositories_state = AgentRepositoriesRouterState::new(
        reachable_repositories,
        repository_branches,
        MacroAuthorizationState::new(Arc::new(authorization_service.clone())),
    );
    let http_runtime_commands_readiness = runtime_commands_readiness.clone();
    let http_port = config.port;
    let pull_requests =
        agent_session_inbound::axum_router::pull_requests::agent_session_pull_request_router(
            AgentSessionRouterState::new(
                agent_session_core::pull_request_links::SessionPullRequestLinkService::new(
                    session_repo.clone(),
                    Arc::new(agent_session_core::audience::EntityAccessSessionView::new(
                        (*entity_access).clone(),
                    )),
                ),
                entity_access.clone(),
                MacroAuthorizationState::new(Arc::new(authorization_service.clone())),
            ),
        );
    let session_task_links = agent_session_inbound::axum_router::task::agent_session_task_router(
        AgentSessionRouterState::new(
            session_tasks,
            entity_access.clone(),
            MacroAuthorizationState::new(Arc::new(authorization_service.clone())),
        ),
    );
    let updates = agent_session_inbound::axum_router::updates::agent_session_updates_router(
        AgentSessionRouterState::new(
            session_repo.clone(),
            entity_access.clone(),
            MacroAuthorizationState::new(Arc::new(authorization_service.clone())),
        ),
    );
    let auto_archive = agent_session_inbound::axum_router::auto_archive::agent_auto_archive_router(
        AgentSessionRouterState::new(
            auto_archive_settings,
            entity_access.clone(),
            MacroAuthorizationState::new(Arc::new(authorization_service.clone())),
        ),
    );
    let code_executions = agent_code_mode_inbound::axum_router::code_execution_router(
        agent_code_mode_inbound::axum_router::CodeExecutionRouterState::new(
            code_mode,
            reviews,
            connected_apps,
            ui_commands,
            entity_access.clone(),
            MacroAuthorizationState::new(Arc::new(authorization_service.clone())),
        ),
    );
    let teammates = agent_code_mode_inbound::teammate_router::teammate_apps_router(
        agent_code_mode_inbound::teammate_router::TeammateAppsRouterState::new(
            teammate_apps,
            MacroAuthorizationState::new(Arc::new(authorization_service.clone())),
        ),
    );
    let sharing = agent_session_inbound::axum_router::sharing::agent_session_sharing_router(
        AgentSessionRouterState::new(
            agent_session_core::sharing::SessionSharingService::new(session_repo.clone()),
            entity_access.clone(),
            MacroAuthorizationState::new(Arc::new(authorization_service.clone())),
        ),
    );
    let conversations = agent_harness_inbound::conversations::agent_conversation_router(
        agent_harness_inbound::conversations::AgentConversationRouterState::new(
            conversations_service,
            MacroAuthorizationState::new(Arc::new(authorization_service.clone())),
        ),
    );
    let tool_approval_answers = tool_approvals_router(ToolApprovalsRouterState::new(
        tool_approvals,
        entity_access.clone(),
        MacroAuthorizationState::new(Arc::new(authorization_service.clone())),
    ));
    let app_connections = agent_harness_inbound::app_connections::app_connections_router(
        agent_harness_inbound::app_connections::AppConnectionsRouterState::new(
            Arc::new(
                agent_harness_core::app_connections::AppConnectedContinuation::new(
                    Arc::new(session_repo.clone()),
                    Arc::new(
                        agent_harness_outbound::connected_apps::ConnectorsConnectedApps::new(
                            Arc::clone(&connectors_service),
                        ),
                    ),
                    Arc::clone(&notification_service),
                ),
            ),
            entity_access.clone(),
            MacroAuthorizationState::new(Arc::new(authorization_service.clone())),
        ),
    );
    let notification_ingress = agent_session_inbound::notifications::notification_router(
        agent_session_inbound::notifications::NotificationRouterState {
            authorization: MacroAuthorizationState::new(Arc::new(authorization_service.clone())),
            service: notification_service,
        },
    );
    let correlation = agent_correlation_inbound::CorrelationState::new(
        agent_correlation_outbound::PgCorrelationRepository(pool.clone()),
        JwtValidationArgs::new_with_secret_manager(config.environment, &secrets).await?,
    );
    let agent_activity = agent_session_inbound::axum_router::activity::router(
        agent_session_inbound::axum_router::activity::AgentActivityState::new(
            activity_outbound::pg_activity_repo::PgActivityRepo::new(pool.clone()),
            entity_access.clone(),
            MacroAuthorizationState::new(Arc::new(authorization_service.clone())),
            agent_tools::build_properties_service(pool.clone(), entity_access.clone()),
        ),
    );
    let agent_git_tasks = tokio_util::task::TaskTracker::new();
    let agent_git_router = agent_git::router(
        agent_git::AgentGitSettings {
            repo_storage_root: &config.repo_storage_root,
            max_repo_size_bytes: config.max_repo_size_bytes,
            pushes_per_minute: config.pushes_per_minute,
        },
        pool.clone(),
        MacroAuthorizationState::new(Arc::new(authorization_service.clone())),
        agent_git_tasks.clone(),
        feature_flags.clone(),
        speech_gateway::VoiceCatalog(speech),
    )
    .await?;
    let screen_router = computer_operator.as_ref().map(|operator| {
        computers::screen::router(computers::screen::ScreenRoutes {
            screens: Arc::clone(&screens),
            activity: Arc::clone(&screen_activity),
            tunnel: Arc::new(computers::screen::tunnel::FleetTunnel::new(
                Arc::clone(operator) as _,
                computer_tasks.clone(),
            )),
            waker: Arc::clone(operator) as _,
            macrod_connection: {
                let runtimes = Arc::clone(&runtimes);
                Arc::new(move |harness| runtimes.connection_of(harness))
            },
            medias: computers::screen::ScreenMedias {
                vnc: Arc::new(computers::screen::media::VncMedia {
                    clipboard: Arc::new(
                        computers::screen::clipboard_secrets::GuestClipboardSecrets::new(
                            Arc::clone(&guest_commands) as _,
                        ),
                    ),
                }),
            },
            shutdown: service_shutdown.clone(),
            authorization_state: MacroAuthorizationState::new(Arc::new(
                authorization_service.clone(),
            )),
        })
    });
    // Who an agent teammate knows, for its owner: read from its awake
    // computer through the operator's exec, never stored.
    let people_router = computer_operator.as_ref().map(|operator| {
        teammates::people_router(
            Arc::new(team_agents_core::people::People::new(
                team_agents_outbound::pg_team_agents_repo::PgTeamAgentsRepo::new(pool.clone()),
                teammate_teams.clone(),
                teammates::TeammateComputers {
                    teams: teammate_teams.clone(),
                    computers: browser_proxies::agent_computers(&pool),
                },
                teammates::GuestPeople::new(Arc::clone(operator) as _, Arc::clone(operator) as _),
                feature_flags.clone(),
                agent_credentials::rollout::PgAgentCreators::new(pool.clone()),
            )),
            MacroAuthorizationState::new(Arc::new(authorization_service.clone())),
        )
    });
    let operational_telemetry = operational_telemetry::router(
        config.macrod_telemetry_signing_key.value(),
        config.macrod_telemetry_signing_key_id.as_deref(),
        config.environment,
        PgHarnessRepo::new(pool.clone()),
        MacroAuthorizationState::new(Arc::new(authorization_service.clone())),
    )
    .context("invalid macrod telemetry assertion configuration")?;
    let http_shutdown = service_shutdown.clone();
    let http = tokio::spawn(async move {
        if let Err(error) = api::setup_and_serve(
            api::ApiStates::new(
                read_state,
                control_state,
                create_state,
                gateway_state,
                model_state,
                repositories_state,
                changes_state,
            )
            .with_agent_correlation(correlation)
            .with_activity(agent_activity)
            .with_sharing(sharing)
            .with_conversations(conversations)
            .with_coding_agents(coding_agents)
            .with_claude_access(match (&computer_operator, &agent_waker) {
                (Some(operator), Some(agent_waker)) => computer_claude
                    .merge(teammates::work_log_reads_router(teammates::WorkLogReads {
                        work_log: Arc::clone(&teammate_work_log),
                        authorization_state: MacroAuthorizationState::new(Arc::new(
                            authorization_service.clone(),
                        )),
                    }))
                    .merge(computers::agent_wake::router(
                        Arc::clone(agent_waker),
                        MacroAuthorizationState::new(Arc::new(authorization_service.clone())),
                    ))
                    .merge(computers::next_wake::router(
                        Arc::clone(operator),
                        MacroAuthorizationState::new(Arc::new(authorization_service.clone())),
                    ))
                    .merge(computers::events::router(
                        Arc::clone(&teammate_events),
                        MacroAuthorizationState::new(Arc::new(authorization_service.clone())),
                    ))
                    .merge(screen_router.unwrap_or_default())
                    .merge(people_router.unwrap_or_default()),
                _ => computer_claude.merge(teammates::work_log_reads_router(
                    teammates::WorkLogReads {
                        work_log: Arc::clone(&teammate_work_log),
                        authorization_state: MacroAuthorizationState::new(Arc::new(
                            authorization_service.clone(),
                        )),
                    },
                )),
            })
            .with_capabilities(capabilities)
            .with_voices(voices)
            .with_browser_network(browser_network)
            .with_runtime_operations(runtime_operations)
            .with_guests(guest_routes)
            .with_mode_choice(mode_choice)
            .with_pull_requests(pull_requests)
            .with_session_tasks(session_task_links)
            .with_updates(updates)
            .with_auto_archive(auto_archive)
            .with_tool_approvals(tool_approval_answers)
            .with_app_connections(app_connections)
            .with_code_executions(code_executions)
            .with_teammates(teammates)
            .with_subagents(subagents_router)
            .with_notifications(notification_ingress)
            .with_operational_telemetry(operational_telemetry)
            .with_cognition(cognition_router)
            .with_universal_input(
                universal_input_inbound::axum_router::axum_router(
                    universal_input_inbound::axum_router::UniversalInputRouterState::new(
                        input_service,
                        MacroAuthorizationState::new(Arc::new(authorization_service.clone())),
                    ),
                )
                .merge(
                    universal_input_inbound::axum_router::thread_due_date_router(
                        universal_input_inbound::axum_router::ThreadDueDateRouterState::new(
                            thread_due_dates,
                            MacroAuthorizationState::new(Arc::new(authorization_service.clone())),
                        ),
                    ),
                ),
            )
            .with_email_reply(email_reply_writer_inbound::reply_writer_router(
                email_reply_writer_inbound::ReplyWriterRouterState::new(
                    reply_writer,
                    MacroAuthorizationState::new(Arc::new(authorization_service.clone())),
                ),
            ))
            .with_scheduling(scheduling_router)
            .with_preview(preview_router)
            .with_agent_git(agent_git_router)
            .with_public_mcp(public_mcp_router)
            .with_listening_signal(http_listening),
            http_runtime_commands_readiness,
            http_port,
            http_shutdown.clone().cancelled_owned(),
        )
        .await
        {
            tracing::error!(error = ?error, "agent harness service http stopped");
            http_shutdown.cancel();
        }
    });

    // The session lease's liveness signal: while this beats, this process's
    // claims are held; when it stops - crash or shutdown - they go stale
    // within REPLICA_STALE_AFTER and any successor can claim. Graceful stops
    // release each claim eagerly in the actor teardown path; this loop is
    // what covers the ungraceful ones.
    let heartbeat_repo = session_repo.clone();
    let heartbeat_readiness = runtime_commands_readiness.clone();
    let heartbeat_rpc_address = replica_rpc_address.clone();
    let heartbeat = tokio::spawn(async move {
        let mut ticker =
            tokio::time::interval(agent_session_core::ports::REPLICA_HEARTBEAT_INTERVAL);
        loop {
            ticker.tick().await;
            if !*heartbeat_readiness.borrow() {
                continue;
            }
            if let Err(error) = heartbeat_repo
                .heartbeat(replica, Some(&heartbeat_rpc_address))
                .await
            {
                tracing::warn!(error = ?error, %replica, "failed to heartbeat harness replica");
            }
        }
    });

    // Keeps vouching for the runtime connections this process holds, including
    // while it drains: they stay live until their sockets close. When this stops
    // in a crash, the leases lapse and those harnesses read offline.
    let presence_renewal = tokio::spawn(async move {
        let mut ticker = tokio::time::interval(RUNTIME_CONNECTION_RENEW_EVERY);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticker.tick().await;
            presence_runtimes.renew_presence().await;
        }
    });

    // Viewers drop a typing indicator nobody refreshes after a few seconds;
    // every turn running here keeps its agent's indicator alive until it ends.
    let typing_harness = harness.clone();
    let typing_heartbeat = tokio::spawn(async move {
        let mut ticker = tokio::time::interval(std::time::Duration::from_secs(3));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticker.tick().await;
            typing_harness.refresh_typing().await;
        }
    });

    let notification_cancel = tokio_util::sync::CancellationToken::new();
    let notification_tasks = tokio_util::task::TaskTracker::new();
    let notification_harness = harness.clone();
    let notification_stop = notification_cancel.clone();
    notification_tasks.spawn(async move {
        let mut ticker = tokio::time::interval(std::time::Duration::from_secs(2));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                () = notification_stop.cancelled() => break,
                _ = ticker.tick() => {
                    tokio::select! {
                        () = notification_stop.cancelled() => break,
                        result = notification_harness.recover_notifications() => {
                            if let Err(error) = result {
                                tracing::warn!(?error, "durable session event recovery failed");
                            }
                        }
                    }
                }
            }
        }
    });

    let runtime_gauge_cancel = tokio_util::sync::CancellationToken::new();
    let runtime_gauge_tasks = tokio_util::task::TaskTracker::new();
    let gauge_harness = harness.clone();
    runtime_gauges::spawn(
        &runtime_gauge_tasks,
        runtime_gauge_cancel.clone(),
        move || runtime_gauges::RuntimeReadings {
            command_workers: gauge_harness.command_workers(),
            hydrated_sessions: gauge_harness.hydrated_sessions(),
            session_actors: session_actors.active_sessions(),
            inmem_conversations: inmem_manager.conversations(),
            inmem_live_agents: inmem_manager.live_agents(),
        },
    );

    // Sessions in a teammate's chain that wait for a fan-out slot start as
    // that teammate's running ones end their turns.
    let fanout_cancel = tokio_util::sync::CancellationToken::new();
    let fanout_tasks = tokio_util::task::TaskTracker::new();
    let fanout_harness = harness.clone();
    let fanout_stop = fanout_cancel.clone();
    fanout_tasks.spawn(async move {
        let mut ticker = tokio::time::interval(FANOUT_SWEEP_INTERVAL);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                () = fanout_stop.cancelled() => break,
                _ = ticker.tick() => {
                    tokio::select! {
                        () = fanout_stop.cancelled() => break,
                        result = fanout_harness.wake_waiting_sessions() => {
                            if let Err(error) = result {
                                tracing::warn!(?error, "failed to wake sessions waiting for a fan-out slot");
                            }
                        }
                    }
                }
            }
        }
    });

    let recovery_harness = harness.clone();
    let dm_recovery = tokio::spawn(async move {
        let mut ticker = tokio::time::interval(std::time::Duration::from_secs(10));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticker.tick().await;
            if let Err(error) = recovery_harness.recover_external_replies().await {
                tracing::error!(?error, "failed to reconcile external agent replies");
            }
            if let Err(error) = recovery_harness.recover_conversations().await {
                tracing::error!(
                    ?error,
                    "failed to reconcile durable agent conversation turns"
                );
            }
        }
    });

    // A hard abort cannot emit a disconnect. Reconcile expired leases so
    // viewers stop showing a turn as working without issuing another command.
    let recovery_repo = session_repo.clone();
    let recovery_realtime = SessionListRealtime::new(
        ConnectionGatewayAgentSessionRealtime::new(
            connection_gateway.clone(),
            session_audience.clone(),
        ),
        session_list_signal.clone(),
        session_list_tasks.clone(),
    );
    let recovery = tokio::spawn(async move {
        let mut ticker =
            tokio::time::interval(agent_session_core::ports::REPLICA_HEARTBEAT_INTERVAL);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticker.tick().await;
            if let Err(error) = agent_session_core::recovery::recover_stale_sessions(
                &recovery_repo,
                &recovery_realtime,
                std::num::NonZeroUsize::new(100).expect("nonzero recovery batch"),
            )
            .await
            {
                tracing::warn!(error = ?error, "failed to recover abandoned agent sessions");
            }
        }
    });

    let trigger_classifier = config
        .typesafe_api_key
        .value()
        .map(typesafe_jev)
        .transpose()
        .context("invalid TYPESAFE_API_KEY")?
        .map(|provider| {
            Arc::new(jev_classifier_core::JevClassifier::new(
                provider,
                recorder.clone(),
            ))
        });

    // Keep trigger generation in this deployment while retaining Kafka as the
    // boundary between channel events and harness commands.
    let mut trigger = tokio::spawn(trigger::supervise(
        pool.clone(),
        config.kafka_brokers.as_ref().to_owned(),
        config.internal_api_key.clone(),
        config.document_storage_service_auth_key.clone(),
        trigger::TriggerServices {
            classifier: trigger_classifier,
            recorder,
            admission,
            messages: message_service,
        },
    ));

    let pull_request_archive_shutdown = service_shutdown.clone();
    let pull_request_archive_brokers = config.kafka_brokers.as_ref().to_owned();
    tokio::spawn(async move {
        if let Err(error) = pull_request_archive::run(
            &pull_request_archive_brokers,
            &pull_request_archive,
            pull_request_archive_shutdown.clone(),
        )
        .await
        {
            tracing::error!(error = ?error, "pull request auto-archive consumer stopped");
            pull_request_archive_shutdown.cancel();
        }
    });

    // Agent teammates' Tasks panes: a changed task assigned to a teammate is
    // pushed to the viewers of its 1:1 DMs, as its status line is.
    let teammate_tasks_shutdown = service_shutdown.clone();
    let teammate_tasks_brokers = config.kafka_brokers.as_ref().to_owned();
    let teammate_tasks = team_agents_core::tasks_changed::TasksChangedPushes::new(
        teammate_tasks::PgTaskTeammates::new(pool.clone()),
        brain_status::HarnessActivityAudience::new(
            pool.clone(),
            channels_outbound::pg_channels_repo::PgChannelsRepo::new(pool.clone()),
            connection_gateway.clone(),
        ),
    );
    tokio::spawn(async move {
        if let Err(error) = teammate_tasks::run(
            &teammate_tasks_brokers,
            teammate_tasks,
            teammate_tasks_shutdown.clone(),
        )
        .await
        {
            tracing::error!(error = ?error, "agent teammate tasks consumer stopped");
            teammate_tasks_shutdown.cancel();
        }
    });

    if let Some(agent_waker) = message_waker {
        let agent_wake_shutdown = service_shutdown.clone();
        let agent_wake_brokers = config.kafka_brokers.as_ref().to_owned();
        let agent_wake_audience =
            computers::agent_wake::messages::PgTeammateAudience::new(pool.clone());
        tokio::spawn(async move {
            if let Err(error) = computers::agent_wake::messages::run(
                &agent_wake_brokers,
                agent_wake_audience,
                agent_waker,
                agent_wake_shutdown.clone(),
            )
            .await
            {
                tracing::error!(error = ?error, "agent teammate wake consumer stopped");
                agent_wake_shutdown.cancel();
            }
        });
    }

    let egress_port = config.egress_port;
    let egress_shutdown = service_shutdown.clone();
    let egress_http = tokio::spawn(async move {
        if let Err(error) = api::serve_egress(
            egress,
            internal_mcp,
            anthropic_gateway,
            egress_port,
            egress_shutdown.clone().cancelled_owned(),
        )
        .await
        {
            tracing::error!(error = ?error, "agent harness service egress stopped");
            egress_shutdown.cancel();
        }
    });

    // The consumer: every agent-session event, filtered to our bot.
    let consumer =
        KafkaEventConsumer::<AgentHarnessConsumerGroup>::from_env(config.kafka_brokers.as_ref())?;
    let consumer = KafkaConsumerAdapter::<AgentHarnessConsumerGroup, ()>::new(consumer)
        .subscribe::<DeclaredMacroEvent>()
        .map_err(|error| {
            anyhow::anyhow!("failed to subscribe to agent session events: {error:?}")
        })?;
    let consumer = HarnessConsumer::new(consumer);

    tracing::info!(
        topics = ?DeclaredMacroEvent::topics(),
        group = AgentHarnessConsumerGroup::GROUP_NAME,
        %bot_id,
        environment = %config.environment,
        "agent harness service listening"
    );

    let mut shutdown = std::pin::pin!(shutdown_signal());
    let mut tasks = tokio::task::JoinSet::new();
    let mut run_error = None;
    loop {
        tokio::select! {
            () = service_shutdown.cancelled() => {
                run_error = Some(anyhow::anyhow!("agent listener stopped unexpectedly"));
                break;
            }
            () = &mut shutdown => {
                tracing::info!("agent harness service shutting down");
                // SIGTERM lands minutes before the process actually stops:
                // ECS keeps the task draining while its heartbeat stays
                // fresh, so peers go on resolving it as a session's live
                // manager and forwarding it commands it will not live to
                // finish - which is how a prompt reaches the harness, gets a
                // 200, and is never seen again. Said here, before any
                // teardown, so the work that follows goes to a replica that
                // is staying.
                internal_rpc_server.begin_draining();
                match draining_sessions.begin_draining().await {
                    Ok(()) => tracing::info!(%replica, "harness replica is draining"),
                    Err(error) => tracing::error!(
                        error = ?error,
                        %replica,
                        "failed to publish the harness replica drain",
                    ),
                }
                break;
            }
            result = &mut trigger => {
                run_error = Some(match result {
                    Ok(()) => anyhow::anyhow!("agent trigger stopped unexpectedly"),
                    Err(error) => anyhow::anyhow!("agent trigger task failed: {error}"),
                });
                break;
            }
            result = consumer.recv() => {
                let message = match result {
                    Ok(message) => message,
                    Err(error) => {
                        tracing::error!(error = ?error, "failed to receive agent session event");
                        continue;
                    }
                };
                let span = consumer_span(&**message.inner(), AgentHarnessConsumerGroup::GROUP_NAME);
                let processing = async {
                    let kafka_message = &**message.inner();
                    let event = match message.decode_payload() {
                        Ok(DeclaredMacroEvent::AgentSessionMacroEvent(event)) => event,
                        Err(error) => {
                            record_span_error(&tracing::Span::current(), &error);
                            tracing::error!(
                                error = ?error,
                                partition = kafka_message.partition(),
                                offset = kafka_message.offset(),
                                "dropping undecodable agent session event"
                            );
                            commit_message(&consumer, kafka_message)?;
                            return Ok::<_, anyhow::Error>(None);
                        }
                    };
                    tracing::Span::current()
                        .record("macro.event.id", tracing::field::display(event.event().event_id));

                    let trigger_event = event.event().event.clone();
                    let runtime = match agent_trigger_bot_id(&trigger_event) {
                        Some(bot_id) => runtime_directory.runtime_for(bot_id).await?,
                        None => None,
                    };
                    let routed = match route_agent_trigger(trigger_event, runtime, &static_file_links) {
                        Ok(routed) => routed,
                        Err(skipped) => {
                            // Info, not debug: a skip is the last visible trace
                            // of a mention this deployment chose not to serve,
                            // and debugging "the bot did not answer" starts here.
                            tracing::info!(?skipped, "skipped an agent session event");
                            commit_message(&consumer, kafka_message)?;
                            return Ok(None);
                        }
                    };

                    let pending = match routed {
                        RoutedTrigger::Command(session_id, command) => {
                            let (session_id, command) = if let HarnessCommand::ConversationMessage(open) = command {
                                let admitted = {
                                    let (harness, open) = (&harness, &open);
                                    conversation_admission::journal(
                                        conversation_admission::ADMISSION_RETRIES,
                                        move || harness.admit_conversation_message(session_id, open.clone()),
                                    )
                                    .await
                                };
                                let admitted = match admitted {
                                    Ok(admitted) => admitted,
                                    Err(error) => {
                                        // Not returned: ending the consumer would stop every
                                        // session this replica runs, and holding the event
                                        // would hold every event behind it. A message the
                                        // journal did record is still run by recovery.
                                        record_span_error(&tracing::Span::current(), &error);
                                        tracing::error!(error = ?error, %session_id, "acknowledging a conversation message the journal could not take");
                                        commit_message(&consumer, kafka_message)?;
                                        return Ok(None);
                                    }
                                };
                                let Some((session_id, open)) = admitted else {
                                    // Its conversation is gone, or its sender may not
                                    // prompt it: every redelivery would be refused too.
                                    tracing::warn!(%session_id, "dropping a conversation message that can no longer be admitted");
                                    commit_message(&consumer, kafka_message)?;
                                    return Ok(None);
                                };
                                (session_id, HarnessCommand::ConversationMessage(open))
                            } else { (session_id, command) };
                            tracing::Span::current()
                                .record("agent.session.id", tracing::field::display(session_id));
                            let event_type = match &command {
                                HarnessCommand::Open(_) => "agent_trigger.new",
                                HarnessCommand::Deliver(_) => "agent_trigger.existing",
                                HarnessCommand::Delete => "agent_trigger.delete",
                                HarnessCommand::ConversationMessage(_) => "agent_trigger.conversation_message",
                                HarnessCommand::SetSandboxSize(_) => {
                                    "agent_trigger.set_sandbox_size"
                                }
                                // Never trigger-borne: queue mutations arrive over
                                // HTTP, and the turn signals and held tool calls are
                                // the harness's own.
                                HarnessCommand::EditQueued { .. }
                                | HarnessCommand::RemoveQueued { .. }
                                | HarnessCommand::SteerQueued { .. }
                                | HarnessCommand::Turn(_)
                                | HarnessCommand::ToolApproval(_)
                                | HarnessCommand::PresentTool { .. }
                                | HarnessCommand::SessionStopped { .. }
                                | HarnessCommand::RuntimeCredential { .. }
                                | HarnessCommand::Reattach
                                | HarnessCommand::AttachAdopted
                                | HarnessCommand::DrainNotifications
                                | HarnessCommand::DispatchWaiting => "agent_trigger.unexpected",
                            };
                            tracing::Span::current().record("macro.event.type", event_type);
                            let execution_span = tracing::info_span!(
                                "harness.execute",
                                agent.session.id = %session_id,
                                agent.command.type = event_type,
                                otel.status_code = tracing::field::Empty,
                                otel.status_description = tracing::field::Empty,
                            );
                            // `execute` admits synchronously, so entering here is
                            // what carries this child context through the queue.
                            let execution = execution_span
                                .in_scope(|| harness.execute(session_id, command));
                            let execution = async move { execution.await.map(drop) };
                            PendingHarnessWork {
                                session_id,
                                span: execution_span,
                                work: Box::pin(execution),
                                description: "executed an agent harness command",
                            }
                        }
                        RoutedTrigger::Announce(session_id, prompt) => {
                            tracing::Span::current()
                                .record("agent.session.id", tracing::field::display(session_id));
                            tracing::Span::current()
                                .record("macro.event.type", "agent_trigger.announce");
                            let execution_span = tracing::info_span!(
                                "harness.announce",
                                agent.session.id = %session_id,
                                otel.status_code = tracing::field::Empty,
                                otel.status_description = tracing::field::Empty,
                            );
                            let harness = harness.clone();
                            PendingHarnessWork {
                                session_id,
                                span: execution_span,
                                work: Box::pin(async move {
                                    harness.announce_external_prompt(session_id, prompt).await
                                }),
                                description: "announced an external prompt",
                            }
                        }
                    };

                    // Conversation messages are journaled before commit and recovered independently
                    // of Kafka. Existing mention traffic keeps its admission policy.
                    commit_message(&consumer, kafka_message)?;
                    Ok(Some(pending))
                }
                .instrument(span.clone())
                .await;

                let pending = match processing {
                    Ok(pending) => pending,
                    Err(error) => {
                        record_span_error(&span, &error);
                        run_error = Some(error);
                        break;
                    }
                };
                if let Some(PendingHarnessWork { session_id, span, work, description }) = pending {
                    tasks.spawn(async move {
                        match work.instrument(span.clone()).await {
                            Ok(()) => tracing::info!(%session_id, description, "agent harness work completed"),
                            Err(error) => {
                                record_span_error(&span, &error);
                                tracing::error!(error = ?error, %session_id, "agent harness work failed");
                            }
                        }
                    });
                }
            }
            Some(result) = tasks.join_next(), if !tasks.is_empty() => {
                if let Err(error) = result {
                    tracing::error!(error = ?error, "agent harness task failed");
                }
            }
        }
    }

    service_shutdown.cancel();
    internal_rpc_server.stop().await;
    computer_tasks.close();
    computer_tasks.wait().await;
    // Solves under way get a while to finish and be recorded; past that
    // the ledger replays them as unavailable.
    brain_tasks.close();
    if tokio::time::timeout(std::time::Duration::from_secs(30), brain_tasks.wait())
        .await
        .is_err()
    {
        tracing::warn!("CAPTCHA solves or brain answers were still running at shutdown");
    }
    // Lets a round in progress commit its lease changes.
    browser_proxy_tasks.close();
    if tokio::time::timeout(browser_proxies::DRAIN_TIMEOUT, browser_proxy_tasks.wait())
        .await
        .is_err()
    {
        tracing::warn!("timed out waiting for the agent browser proxy round to finish");
    }
    scheduling_runtime.stop();
    cognition_runtime.stop();
    notification_cancel.cancel();
    notification_tasks.close();
    notification_tasks.wait().await;
    fanout_cancel.cancel();
    fanout_tasks.close();
    fanout_tasks.wait().await;
    runtime_gauge_cancel.cancel();
    runtime_gauge_tasks.close();
    runtime_gauge_tasks.wait().await;
    auto_archive_tasks.close();
    auto_archive_tasks.wait().await;
    activity_summary_tasks.close();
    activity_summary_tasks.wait().await;
    http.abort();
    if let Err(error) = agent_git::drain(&agent_git_tasks).await {
        tracing::warn!(error = ?error, "agent git processes outlived shutdown");
    }
    trigger.abort();
    egress_http.abort();
    heartbeat.abort();
    presence_renewal.abort();
    dm_recovery.abort();
    typing_heartbeat.abort();
    recovery.abort();
    runtime_commands.abort();
    if let Some((sessions, public, routines, _)) = &code_runner {
        tokio::join!(sessions.shutdown(), public.shutdown(), routines.shutdown());
    }
    let stop_failures = container_shutdown.shutdown_all().await;
    if stop_failures > 0 {
        tracing::error!(stop_failures, "some sandboxes failed to stop");
    }

    while let Some(result) = tasks.join_next().await {
        if let Err(error) = result {
            tracing::error!(error = ?error, "agent harness task failed during shutdown");
        }
    }

    // Drain per-session realtime workers and list publishers only after HTTP,
    // sandboxes, and harness tasks have stopped producing session frames.
    session_realtime_shutdown.cancel();
    session_realtime_tasks.close();
    if tokio::time::timeout(
        std::time::Duration::from_secs(5),
        session_realtime_tasks.wait(),
    )
    .await
    .is_err()
    {
        tracing::warn!("timed out draining async agent session realtime publishes");
    }
    session_list_tasks.close();
    session_list_tasks.wait().await;
    crm_change_tasks.close();
    crm_change_tasks.wait().await;

    // Running imports stop at their next checkpoint and hand their runs over.
    import_jobs.hand_over().await;

    service_shutdown.cancel();
    cognition_runtime.shutdown().await;
    scheduling_runtime.shutdown().await;
    event_broker_tracker.close();
    if tokio::time::timeout(
        std::time::Duration::from_secs(10),
        event_broker_tracker.wait(),
    )
    .await
    .is_err()
    {
        tracing::warn!("timed out draining in-memory agent event publishes");
    }

    match run_error {
        Some(error) => Err(error),
        None => Ok(()),
    }
}
