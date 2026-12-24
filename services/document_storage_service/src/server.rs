//! The service's composition root: reads config and wires every adapter and
//! domain service into the HTTP server and its background workers.

use crate::{
    api::{
        self, MACRO_INTERNAL_USER_ID,
        context::{
            ApiContext, AuthorizationService, DocumentStorageServiceAuthKey, DssOwnedPurgeState,
            TaskPropertiesAdapter,
        },
    },
    config::{
        self, CalEventTypeContentNamesKey, CalWebhookSecretKey, Config, Environment,
        MetaAccessToken, MetaPixelId, MetaTestEventCode,
    },
    db_pools, outbound,
    service::{self, s3::S3},
};
use analytics_client::{AnalyticsClient, AnalyticsClientConfig, MetaConfig};
use anyhow::Context;
use calendar_events_core::reminder_dispatch::CalendarReminderDispatchService;
use calendar_events_inbound::axum_router::CalendarRouterState;
use calendar_events_inbound::dispatch_worker::CalendarReminderDispatchWorker;
use calendar_events_outbound::notification_notifier::NotificationCalendarReminderNotifier;
use calendar_events_outbound::sqs_dispatch_queue::SqsCalendarDispatchQueue;
use channels_inbound::{axum_router::ChannelsRouterState, list_router::ChannelListRouterState};
use channels_outbound::{
    connection_gateway_realtime::ConnectionGatewayChannelRealtimePublisher,
    contacts_dispatcher::ContactsChannelDispatcher,
    notification_sender::{NotificationChannelSender, NotificationReaderCompletion},
    pg_channel_reference_share_permissions::PgChannelReferenceSharePermissions,
    pg_channels_repo::PgChannelsRepo,
    pg_side_effect_context::PgChannelSideEffectContext,
};
use collab_surface_inbound::axum_router::CollabSurfaceRouterState;
use connection_gateway_client::client::ConnectionGatewayClient;
use documents_core::models::CloudFrontConfig;
use documents_core::service::DocumentServiceImpl;
use documents_inbound::axum_router::DocumentRouterState;
use documents_outbound::pg_document_repo::PgDocumentRepo;
use documents_outbound::s3_upload_url::S3UploadUrlAdapter;
use dynamodb_client::DynamodbClient;
use embedding::embedding_provider::openai::TextEmbedding3Small;
use entity_registry_core::OwnerGrantPolicy;
use entity_registry_db_utils::OwnedEntityRegistrar;
use github_inbound::pull_request_index_router::PullRequestIndexRouterState;
use github_outbound::connection_gateway_realtime::ConnectionGatewayGithubRealtime;
use github_outbound::github_sync_client::GithubSyncClientImpl;
use github_outbound::pg_github_sync_repo::PgGithubSyncRepo;
use github_outbound::pull_request_diff::GithubPullRequestDiffClient;
use github_outbound::pull_request_images::GithubPullRequestImageClient;
use graphql_scheduled_action::ScheduledActionGraphqlContext;
use harnesses_outbound::pg_harness_repo::PgHarnessRepo;
use lexical_client::LexicalClient;
use macro_auth::middleware::decode_jwt::JwtValidationArgs;
use macro_env_var::maybe_env_vars;
use macro_sha_count_client::Redis;
use notification_inbound::notification_consumer::NotificationTopicConsumer;
use notification_outbound::queue::SqsQueue;
use opensearch_client::OpensearchClient;
use scheduled_action_core::read_service::ScheduledActionReadServiceImpl;
use scheduled_action_outbound::pg_scheduled_action_repo::PgScheduledActionRepo;
use secretsmanager_client::SecretManager;
use service_urls::AiEditingWorkerUrl;
use service_urls::{ConnectionGatewayUrl, LexicalServiceUrl};
use service_urls::{StaticFileServiceUrl, SyncServiceUrl};
use soup_realtime_core::service::{SoupRealtimeConsumerService, SoupRealtimeServiceImpl};
use soup_realtime_inbound::{
    kafka_consumer::run_entity_update_consumer, soup_consumer::SoupTopicConsumer,
};
use soup_realtime_outbound::{
    entity_access::EntityAccessExpander, kafka_publisher::KafkaSoupRealtimePublisher,
};
use sqlx::{PgPool, postgres::PgPoolOptions};
use std::{sync::Arc, time::Duration};
use sync_service_client::SyncServiceClient;
use task_dedup_core::service::{TaskDedupService, TaskDuplicateDetection};
use task_dedup_outbound::{
    cohere::CohereReranker,
    connection_gateway::ConnectionGatewayTaskDedupNotifier,
    judge::AgentDuplicateJudge,
    postgres::{PgTaskMatchRepo, PgTaskVectorDb},
};
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use {
    account_manager_core::service::AccountManagerServiceImpl,
    account_manager_inbound::axum_router::AccountManagerRouterState,
    account_manager_outbound::dm_delivery::DmAccountManagerDelivery,
    account_manager_outbound::notices::IngressAccountManagerNotifier,
    account_manager_outbound::pg_account_manager_repo::PgAccountManagerRepo,
};
use {
    agent_session_realtime_core::service::AgentSessionLogConsumerService,
    agent_session_realtime_outbound::redis_stream::consumer::RedisLogStreamConsumer,
};
use {bots_core::service::BotServiceImpl, bots_outbound::pg_bots_repo::PgBotsRepo};
use {
    calcom_webhooks_core::service::CalConfig, calcom_webhooks_core::service::CalEventMeta,
    calcom_webhooks_core::service::CalWebhookServiceImpl,
    calcom_webhooks_inbound::cal_webhook_router::CalWebhookRouterState,
    calcom_webhooks_outbound::analytics_client::AnalyticsClientSink,
};
use {
    call_core::service::CallServiceImpl, call_inbound::axum_router::CallRouterState,
    call_inbound::axum_router::InternalCallRouterState,
    call_inbound::axum_router::WebhookRouterState,
    call_outbound::ai_call_summarizer::AiCallSummarizer,
    call_outbound::livekit_rtc_client::LivekitRtcClient, call_outbound::pg_call_repo::PgCallRepo,
    call_outbound::pg_voice_repo::PgVoiceRepo,
    call_outbound::s3_recording_storage::RecordingCloudFrontConfig,
    call_outbound::s3_recording_storage::S3RecordingStorage,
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
    email_core::ports::ReadonlyEmailPreviewAdapter, email_core::service::EmailServiceImpl,
    email_outbound::EmailPgRepo,
};
use {
    favorites_core::mutation_service::FavoritesMutationServiceImpl,
    favorites_core::service::FavoritesServiceImpl,
    favorites_inbound::axum_router::FavoritesRouterState,
    favorites_outbound::pg_favorites_repo::PgFavoritesRepo,
};
use {
    folder_core::service::ProjectServiceImpl, folder_inbound::axum_router::ProjectRouterState,
    folder_outbound::DynamoBulkUploadAdapter, folder_outbound::PgProjectRepo,
    folder_outbound::S3ProjectUploadAdapter, folder_outbound::ShaCountAdapter,
    folder_outbound::SqsProjectSearchIndexer,
};
use {
    foreign_entity_core::service::ForeignEntityServiceImpl,
    foreign_entity_inbound::axum_router::ForeignEntityRouterState,
    foreign_entity_outbound::pg_foreign_entity_repo::PgForeignEntityRepo,
};
use {
    frecency_core::services::FrecencyQueryServiceImpl,
    frecency_outbound::postgres::FrecencyPgStorage,
};
use {
    github_core::service::GithubSyncConfig, github_core::service::GithubSyncServiceImpl,
    github_core::service::InstallationTokenConfig, github_core::service::InstallationTokenService,
    github_core::service::PullRequestIndexService,
};
use {
    github_pull_requests_core::service::GithubPullRequestChangesServiceImpl,
    github_pull_requests_core::service::GithubPullRequestChangesetStore,
    github_pull_requests_core::service::GithubPullRequestImagesServiceImpl,
    github_pull_requests_core::service::GithubPullRequestServiceImpl,
    github_pull_requests_inbound::axum_router::GithubPullRequestRouterState,
    github_pull_requests_inbound::changes_router::GithubPullRequestChangesRouterState,
    github_pull_requests_inbound::images_router::GithubPullRequestImagesRouterState,
    github_pull_requests_outbound::pg_github_pull_request_repo::PgGithubPullRequestRepo,
    github_pull_requests_outbound::s3_patch_store::S3GithubPullRequestPatchStore,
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
use {
    macro_event_broker_core::MacroEventBrokerService,
    macro_event_broker_outbound::kafka_event_publisher::KafkaEventPublisher,
};
use {
    notification_core::service::NotificationReaderService,
    notification_core::service::PlatformArnConfig,
    notification_core::service::SqsNotificationIngress,
    notification_core::service::WebSocketNotificationConsumerService,
};
use {
    project_core::service::InitiativeServiceImpl,
    project_inbound::axum_router::InitiativeRouterState, project_outbound::PgInitiativeRepo,
};
use {
    properties_core::PropertiesServiceImpl,
    properties_outbound::notification_service::NotificationServiceImpl,
    properties_outbound::permission_service::PermissionServiceImpl,
    properties_outbound::properties_pg_repo::PropertiesPgRepo,
};
use {rate_limit_core::RateLimitServiceImpl, rate_limit_outbound::redis::RedisRateLimitAdapter};
use {
    reminders_core::service::dispatch::ReminderDispatchService,
    reminders_inbound::axum_router::RemindersRouterState,
    reminders_inbound::dispatch_worker::DispatchWorker,
    reminders_outbound::notification_notifier::NotificationReminderNotifier,
    reminders_outbound::pg_reminders_repo::PgRemindersRepo,
    reminders_outbound::sqs_dispatch_queue::SqsDispatchQueue,
};
use {
    soup_core::service::SoupImpl, soup_inbound::axum_router::SoupRouterState,
    soup_outbound::pg_soup_repo::PgSoupRepo,
};
use {
    system_properties_core::service::SystemPropertiesServiceImpl,
    system_properties_outbound::pgpool::PgSystemPropertiesRepository,
};
use {
    user_api_key_core::service::UserApiKeyServiceImpl,
    user_api_key_inbound::axum_router::UserApiKeyRouterState,
    user_api_key_outbound::pg_user_api_keys_repo::PgUserApiKeysRepo,
};

const SOUP_CONSUMER_RESTART_MAX_DELAY_SECS: u64 = 60;
const SOUP_CONSUMER_RESTART_ALERT_THRESHOLD: u32 = 5;

fn soup_consumer_restart_delay(consecutive_failures: u32) -> Duration {
    let exponent = consecutive_failures.saturating_sub(1).min(6);
    Duration::from_secs((1_u64 << exponent).min(SOUP_CONSUMER_RESTART_MAX_DELAY_SECS))
}

maybe_env_vars! {
    struct AppleBundleId;
    struct SnsApnsVoipPlatformArn;
}

/// Build the service from the environment and serve until shutdown.
// Not a `pub async fn`: see CS-73.
pub fn run() -> impl Future<Output = anyhow::Result<()>> {
    run_server()
}

async fn run_server() -> anyhow::Result<()> {
    let env = Environment::new_or_prod();

    let aws_config = macro_aws_config::get_macro_aws_config().await;

    let secretsmanager_client = secretsmanager_client::SecretsManager::new(
        aws_sdk_secretsmanager::Client::new(&aws_config),
    );

    // Parse our configuration from the environment, then resolve any secret-manager backed values.
    let config = Config::from_env()
        .context("expected to be able to generate config")?
        .resolve_remote_secrets(env, &secretsmanager_client)
        .await
        .context("expected to be able to resolve config secrets")?;
    let non_user_owners = config.non_user_owners()?;
    let flag_settings = feature_flags_outbound::FlagSettings::new(
        config.feature_flags_source,
        config.feature_flags_refresh_secs,
        config.environment,
    )
    .map_err(|error| anyhow::anyhow!("invalid feature flag configuration: {error}"))?;

    tracing::trace!("initialized config");

    let primary_limits = db_pools::primary_limits(config.environment);

    let db = PgPoolOptions::new()
        .min_connections(primary_limits.min_connections)
        .max_connections(primary_limits.max_connections)
        .acquire_timeout(primary_limits.acquire_timeout)
        .connect_with(
            db_pools::connect_options(&config.database_url).context("could not parse db url")?,
        )
        .await
        .context("could not connect to db")?;

    tracing::trace!(
        min_connections = primary_limits.min_connections,
        max_connections = primary_limits.max_connections,
        "initialized db connection"
    );

    let readonly_limits = db_pools::readonly_limits(config.environment);

    let readonly_connection = async {
        PgPoolOptions::new()
            .min_connections(readonly_limits.min_connections)
            .max_connections(readonly_limits.max_connections)
            .acquire_timeout(readonly_limits.acquire_timeout)
            .connect_with(db_pools::connect_options(&config.database_url_readonly)?)
            .await
    };

    let (readonly_db, readonly_is_replica) = match readonly_connection.await {
        Ok(pool) => {
            tracing::trace!(
                min_connections = readonly_limits.min_connections,
                max_connections = readonly_limits.max_connections,
                "initialized readonly db connection"
            );
            (pool, true)
        }
        Err(e) => {
            tracing::warn!(error=?e, "failed to connect to readonly db, falling back to primary");
            (db.clone(), false)
        }
    };

    // Sync stream pages' Soup lists read on connections of their own (see
    // `db_pools::sync_stream_limits`), from the same database the readonly
    // pool reads.
    let sync_stream_limits = db_pools::sync_stream_limits(config.environment);
    let sync_stream_db = PgPoolOptions::new()
        .min_connections(sync_stream_limits.min_connections)
        .max_connections(sync_stream_limits.max_connections)
        .acquire_timeout(sync_stream_limits.acquire_timeout)
        .connect_lazy_with(db_pools::sync_stream_connect_options(
            &readonly_db.connect_options(),
        ));

    let dynamo_db = aws_sdk_dynamodb::Client::new(&aws_config);

    let dynamodb_client = DynamodbClient::new_from_client(
        dynamo_db.clone(),
        Some(config.bulk_upload_requests_table.as_ref().to_string()),
    );
    tracing::trace!("initialized dynamodb client");

    let s3_client = macro_aws_config::s3_client().await;

    tracing::trace!("initialized s3 client");

    let search_event_queue = macro_queues::SearchEventQueue::new();
    let document_delete_queue = macro_queues::DocumentDeleteQueue::new();
    let contacts_queue = macro_queues::ContactsQueue::new();
    let notification_queue = macro_queues::NotificationIngressQueue::new();
    let gmail_ops_queue = macro_queues::GmailOpsQueue::new();
    let email_scheduled_queue = macro_queues::EmailScheduledQueue::new();
    let reminder_dispatch_queue = macro_queues::ReminderDispatchQueue::new();
    let calendar_reminder_dispatch_queue = macro_queues::CalendarReminderDispatchQueue::new();
    let sqs_client = sqs_client::SQS::new(aws_sdk_sqs::Client::new(&aws_config))
        .search_event_queue(&search_event_queue)
        .document_delete_queue(&document_delete_queue)
        .gmail_ops_queue(&gmail_ops_queue)
        .gmail_label_write_batches(config.gmail_label_write_batches_enabled)
        .email_scheduled_queue(&email_scheduled_queue);
    let webhook_event_queue = webhook_outbound::SqsWebhookQueue::new(
        Arc::new(sqs_client.clone()),
        macro_queues::WebhookEventQueue::new().to_string(),
        config.webhook_queue_max_messages,
        config.webhook_queue_wait_time_seconds,
    );

    let contacts_ingress = Arc::new(contacts_core::service::SqsContactsIngress {
        queue: contacts_outbound::ingress::SqsContactsQueue::new(
            aws_sdk_sqs::Client::new(&aws_config),
            contacts_queue.to_string(),
        ),
    });

    tracing::trace!("initialized sqs client");

    // Redis handles it own connection pool internally. Each time we use redis
    // we should be using redis_client.get_connection() to grab a specific connection
    let redis_client = redis::Client::open(config.redis_uri.to_string().as_ref())
        .expect("could not connect to redis client");

    match redis_client.get_connection().is_err() {
        true => {
            tracing::error!("unable to connect to redis");
        }
        false => {
            tracing::trace!("initialized redis connection");
        }
    }

    let dss_auth_key = DocumentStorageServiceAuthKey::new()?;

    let conn_gateway_client = ConnectionGatewayClient::new(
        config.internal_api_key.to_string(),
        ConnectionGatewayUrl::new()?.to_string(),
    );

    let sync_service_client = Arc::new(SyncServiceClient::new(
        config.sync_service_auth_key.as_ref().to_string(),
        SyncServiceUrl::new()?.to_string(),
    ));

    let lexical_client = Arc::new(LexicalClient::new(
        config.internal_api_key.to_string(),
        LexicalServiceUrl::new()?.to_string(),
    ));

    let jwt_validation_args =
        JwtValidationArgs::new_with_secret_manager(config.environment, &secretsmanager_client)
            .await?;

    let consumer_cancellation_token = CancellationToken::new();
    let consumer_tracker = TaskTracker::new();
    let event_broker_tracker = TaskTracker::new();
    consumer_tracker.spawn(db_pools::report_usage(
        "primary",
        db.clone(),
        consumer_cancellation_token.clone(),
    ));
    if readonly_is_replica {
        consumer_tracker.spawn(db_pools::report_usage(
            "readonly",
            readonly_db.clone(),
            consumer_cancellation_token.clone(),
        ));
    }
    consumer_tracker.spawn(db_pools::report_usage(
        "sync_stream",
        sync_stream_db.clone(),
        consumer_cancellation_token.clone(),
    ));
    let import_jobs = agent_tools::ImportJobs::new();
    let macro_event_broker = MacroEventBrokerService::new(
        KafkaEventPublisher::new(config.kafka_brokers.as_ref())
            .context("failed to create kafka event publisher")?,
        macro_event_broker_outbound::spawner::TrackedSpawner::new(event_broker_tracker.clone()),
    );
    let internal_rpc_credentials = macro_rpc::tls::InternalRpcCredentials::load()
        .context("failed to load internal RPC credentials (INTERNAL_RPC_CERTIFICATE, INTERNAL_RPC_PRIVATE_KEY, INTERNAL_RPC_CA_BUNDLE)")?;
    // Report our own certificate's expiry for as long as this process runs.
    let _internal_rpc_certificate_expiry =
        macro_rpc::tls::report_certificate_expiry(&internal_rpc_credentials.certificate_pem)
            .context("INTERNAL_RPC_CERTIFICATE is not a readable certificate")?;
    let auth_rpc_client = Arc::new(
        authentication_service_rpc::client::AuthRpcClient::connect(
            &service_urls::AuthServiceRpcUrl::new()?,
            &service_urls::AuthServiceRpcIdentity::new()?,
            &internal_rpc_credentials,
        )
        .context("failed to build the authentication service client")?,
    );
    let email_rpc_client = email_service_rpc::client::EmailRpcClient::connect(
        &service_urls::EmailServiceRpcUrl::new()?,
        &service_urls::EmailServiceRpcIdentity::new()?,
        &internal_rpc_credentials,
    )
    .context("failed to build the email service client")?;

    let bots_repo = PgBotsRepo::new(db.clone());
    // This process's one connectors composition: the agent API and the
    // Macro agent's tools read connections only through it. `None` where the
    // MCP credentials key is not configured.
    let connectors = match integration_catalog::config::CatalogConfig::from_reader_env(env)
        .await
        .map_err(|report| anyhow::anyhow!("failed to read the catalog configuration: {report:?}"))?
    {
        Some(catalog_config) => Some(
            integration_catalog::composition::compose(
                catalog_config,
                db.clone(),
                Arc::new(redis_client.clone()),
                auth_rpc_client.as_ref().clone(),
            )
            .map_err(|report| anyhow::anyhow!("failed to compose connectors: {report:?}"))?,
        ),
        None => None,
    };
    // One real signed login to the connector with this service's own client
    // key, so a key or JWKS mistake shows at deploy. Never fails startup.
    if let Some(composed) = &connectors {
        composed.start();
    }
    // The agent API checks a newly selected MCP app against the connectors
    // catalog, the same check the ConfigureAgent tool makes.
    let bots_service = BotServiceImpl::new(
        bots_repo,
        macro_event_broker.clone(),
        harnesses_core::service::HarnessServiceImpl::new(
            PgHarnessRepo::new(db.clone()),
            hosted_runtimes_outbound::pg::PgComputerAgents::new(db.clone()),
        ),
    )
    .with_mcp_apps(agent_tools::ConnectorsAppCatalog::new(
        connectors
            .as_ref()
            .map(|composed| composed.connectors.clone()),
    ));

    let authorization_service: AuthorizationService = MacroAuthorizationServiceImpl::new(
        MacroAuthJwtValidator::new(jwt_validation_args.clone()),
        InternalAuthConfig {
            api_key: dss_auth_key.as_ref().to_string(),
            default_user_id: Some(MACRO_INTERNAL_USER_ID.to_string()),
        },
        PgBotAuthorizer::new(PgBotAuthorizationRepo::new(db.clone())),
        PgUserApiKeyAuthorizer::new(PgUserApiKeyAuthorizationRepo::new(db.clone())),
    )
    .with_harness_authorizer(PgHarnessAuthorizer::new(PgHarnessAuthorizationRepo::new(
        db.clone(),
    )));
    let authorization_state = MacroAuthorizationState::new(Arc::new(authorization_service));
    let harnesses_service = harnesses_core::service::HarnessServiceImpl::new(
        PgHarnessRepo::new(db.clone()),
        hosted_runtimes_outbound::pg::PgComputerAgents::new(db.clone()),
    );

    // Initialize OpenSearch client
    let opensearch_client = OpensearchClient::new(
        config.opensearch_url.to_string(),
        config.opensearch_username.to_string(),
        config.opensearch_password.to_string(),
    )
    .context("unable to create opensearch client")?;

    if let Err(e) = opensearch_client.health().await {
        tracing::error!(error=?e, "error connecting to opensearch");
        return Err(e);
    }
    tracing::trace!("initialized opensearch client");

    let frecency_storage = FrecencyPgStorage::new(db.clone());
    let frecency_service = FrecencyQueryServiceImpl::new(frecency_storage.clone());
    let flags = feature_flags_outbound::FeatureFlagsClient::new(
        &flag_settings,
        config.posthog_api_key.as_ref(),
        // Availability checks on interactive paths must fail closed promptly.
        Duration::from_millis(300),
    )
    .map_err(|error| anyhow::anyhow!("invalid feature flag configuration: {error}"))?;
    // The agent-permissions flag bounds its own reads (a person's first read
    // waits up to `FLAG_READ_TIMEOUT`, refreshes run behind), so its client
    // must not cut them off at the 300 ms above: a call opening a new
    // connection to PostHog often takes longer.
    let agent_permissions_flags = feature_flags_outbound::FeatureFlagsClient::new(
        &flag_settings,
        config.posthog_api_key.as_ref(),
        agent_permissions_outbound::flag::FLAG_REFRESH_TIMEOUT,
    )
    .map_err(|error| anyhow::anyhow!("invalid feature flag configuration: {error}"))?;
    let flag_refresh = flag_settings.refresh();
    // Read once here and fixed for this task's lifetime; a flip reaches the
    // listings at the next start.
    let soup_source_items_enabled = crate::soup_source_items::read_at_startup(&flags).await;
    let sync_stream_switch = Arc::new(
        crate::api::graphql_soup::stream::switch::SyncStreamSwitch::new(
            flags.clone(),
            flag_refresh,
        ),
    );
    let mailbox_action_chunks =
        email_core::models::mailbox_action::MailboxActionChunking::default();
    consumer_tracker.spawn(feature_flags_core::polling::run(
        flags.clone(),
        feature_flags_core::polling::DefaultOffFlag {
            key: email_core::models::mailbox_action::MAILBOX_ACTION_CHUNKS_FLAG,
            name: "mailbox action chunks",
            context: feature_flags_core::ServiceContext::new(
                email_core::models::mailbox_action::MAILBOX_ACTION_FLAGS_CONTEXT,
            ),
            set: {
                let switch = mailbox_action_chunks.clone();
                move |enabled| switch.set(enabled)
            },
        },
        flag_refresh,
        consumer_cancellation_token.clone().cancelled_owned(),
    ));
    let entity_access_service =
        Arc::new(entity_access_core::service::EntityAccessServiceImpl::new(
            entity_access_outbound::PgAccessRepository::new(db.clone()),
        ));
    // Email workers own automatic domain enrichment; explicit logo imports
    // use the image proxy and static image client below.
    let crm_record_changes: Arc<dyn crm_core::record_changes::RecordChanges> = Arc::new(
        soup_realtime_outbound::crm_records::SoupCrmRecordChanges::new(
            Arc::new(SoupRealtimeServiceImpl::new(
                EntityAccessExpander::new(entity_access_service.as_ref().clone()),
                KafkaSoupRealtimePublisher::new(macro_event_broker.clone()),
            )),
            Arc::new(EntityAccessExpander::new(
                entity_access_service.as_ref().clone(),
            )),
            event_broker_tracker.clone(),
        ),
    );
    let crm_service = crm_core::service::CrmServiceImpl::new(
        crm_outbound::companies_repo::CompaniesRepositoryImpl::new(db.clone()),
        crm_outbound::no_op_resolver::NoOpCompanyMetadataResolver,
    )
    .with_company_logo_images(Arc::new(
        crm_outbound::company_logo_images::StaticCompanyLogoImages::new(
            static_file_service_client::StaticFileServiceClient::with_timeout(
                config.internal_api_key.to_string(),
                service_urls::StaticFileServiceUrl::new()?.to_string(),
                std::time::Duration::from_secs(15),
            ),
            service_urls::ImageProxyServiceUrl::new()?.as_ref(),
            config.internal_api_key.as_ref(),
        )?,
    ))
    .with_phone_rollout(Arc::new(crm_outbound::phone_rollout::FlaggedContactPhones(
        flags.clone(),
    )))
    .with_thread_exclusion_gate(Arc::new(
        crm_outbound::thread_exclusions::FlaggedThreadExclusions(flags.clone()),
    ))
    .with_multi_inbox_email_gate(Arc::new(crm_outbound::multi_inbox::FlaggedMultiInboxEmail(
        flags.clone(),
    )))
    .with_selective_email_gate(Arc::new(crm_outbound::email_policy::FlaggedSelectiveEmail(
        flags.clone(),
    )))
    .with_private_records_gate(Arc::new(
        crm_outbound::record_visibility::FlaggedPrivateRecords(flags.clone()),
    ))
    .with_record_changes(crm_record_changes.clone());

    // Gmail send-as lookups for the composer and the Macro agent's email tools.
    let send_as_auth_client = auth_rpc_client;
    let email_service = EmailServiceImpl::new(
        EmailPgRepo::new(
            db.clone(),
            std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(db.clone())),
        )
        .with_rule_discovery(Arc::new(
            crm_outbound::email_rule_discovery::PgEmailRuleDiscovery,
        ))
        .with_action_chunking(mailbox_action_chunks),
        frecency_service.clone(),
        email_outbound::sqs_enqueuer::SqsEmailEnqueuer(sqs_client.clone()),
        crm_service.clone(),
        entity_access_management_core::service::EntityAccessManagementServiceImpl::new(
            entity_access_management_outbound::PgRepository::new(db.clone()),
        ),
        config.sent_undo_delay_secs,
    )
    .with_sender_provider(email_outbound::GmailSenderProvider::new(
        gmail_client::GmailClient::without_watch(),
        email_outbound::GmailTokenProviderImpl::lazy(
            redis_client.clone(),
            send_as_auth_client.clone(),
        ),
    ))
    .with_shared_thread_replies(email_outbound::EntityAccessSharedThreadReplies::new(
        db.clone(),
        (*entity_access_service).clone(),
    ))
    .with_macro_event_broker(macro_event_broker.clone());
    let readonly_email_service = ReadonlyEmailPreviewAdapter(
        EmailServiceImpl::new(
            EmailPgRepo::new(
                readonly_db.clone(),
                std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
                    readonly_db.clone(),
                )),
            )
            .with_rule_discovery(Arc::new(
                crm_outbound::email_rule_discovery::PgEmailRuleDiscovery,
            )),
            frecency_service.clone(),
            email_outbound::sqs_enqueuer::SqsEmailEnqueuer(sqs_client.clone()),
            crm_service.clone(),
            entity_access_management_core::service::EntityAccessManagementServiceImpl::new(
                entity_access_management_outbound::PgRepository::new(readonly_db.clone()),
            ),
            0,
        )
        .with_macro_event_broker(macro_event_broker.clone()),
    );
    let system_properties_service =
        SystemPropertiesServiceImpl::new(PgSystemPropertiesRepository::new(db.clone()));
    let ingress_queue = SqsQueue::new(
        aws_sdk_sqs::Client::new(&aws_config),
        notification_queue.to_string(),
    );
    let notification_ingress_service = Arc::new(SqsNotificationIngress {
        queue: ingress_queue.clone(),
    });
    let graphql_notification_reader: Arc<agent_tools::ToolNotificationService> =
        Arc::new(NotificationReaderService {
            repository: notification_outbound::repository::DbNotificationRepository::new(
                db.clone(),
            ),
            queue: agent_tools::ToolNotificationQueue::Sqs(ingress_queue.clone()),
            sns_endpoint: agent_tools::NoOpSnsEndpointManager,
            platform_config: PlatformArnConfig {
                apns_platform_arn: String::new(),
                fcm_platform_arn: String::new(),
                apns_voip_platform_arn: String::new(),
            },
            realtime: notification_core::ports::NoopNotificationRealtimePublisher,
        });
    // State changes made through GraphQL are published, so every session of
    // the viewer's hears them.
    let graphql_notification_writer: Arc<crate::api::context::GraphqlNotificationWriter> =
        Arc::new(NotificationReaderService {
            repository: notification_outbound::repository::DbNotificationRepository::new(
                db.clone(),
            ),
            queue: agent_tools::ToolNotificationQueue::Sqs(ingress_queue.clone()),
            sns_endpoint: agent_tools::NoOpSnsEndpointManager,
            platform_config: PlatformArnConfig {
                apns_platform_arn: String::new(),
                fcm_platform_arn: String::new(),
                apns_voip_platform_arn: String::new(),
            },
            realtime: notification_outbound::kafka_notification_realtime::KafkaNotificationRealtimePublisher::new(
                macro_event_broker.clone(),
            ),
        });
    tracing::trace!("initialized notification ingress service");

    let permission_checker = PermissionServiceImpl::new(db.clone(), entity_access_service.clone());
    let notification_service = NotificationServiceImpl::new(
        SqsNotificationIngress {
            queue: ingress_queue,
        },
        db.clone(),
    );
    let properties_service = Arc::new(
        PropertiesServiceImpl::new(
            PropertiesPgRepo::new(db.clone()),
            Some(permission_checker),
            Some(notification_service),
        )
        .with_event_broker(macro_event_broker.clone())
        .with_agent_assignees(Arc::new(
            bots_core::assignee_agents::BotRepoAgentAssignees::new(PgBotsRepo::new(db.clone())),
        ))
        .with_initiative_assignees(Arc::new(
            project_outbound::InitiativeAssigneeAdapter::new(PgInitiativeRepo::new(db.clone())),
        )),
    );
    let task_dependency_repository =
        properties_outbound::task_dependency_state::PgTaskDependencyStateRepository::new(
            db.clone(),
        );

    // Create the channel list service used by soup.
    // Create the legacy channel list router state for routes mounted under /comms.
    let agent_dm_profiles = Arc::new(outbound::agent_dm_authorizer::AgentDmProfileReader::new(
        PgChannelsRepo::new(db.clone()),
        PgBotsRepo::new(db.clone()),
    ));
    let channel_list_state = ChannelListRouterState::new(
        ChannelListServiceImpl::new(
            PgChannelsRepo::new(db.clone()),
            PgChannelsRepo::new(db.clone()),
            frecency_storage.clone(),
        )
        .with_agent_dm_profiles(agent_dm_profiles.clone()),
        authorization_state.clone(),
    );

    let s3 = Arc::new(S3::new(
        s3_client,
        config.document_storage_bucket.as_ref(),
        config.docx_document_upload_bucket.as_ref(),
        config.upload_staging_bucket.as_ref(),
    ));
    let system_properties_service = Arc::new(system_properties_service);

    let owned_entity_registrar =
        OwnedEntityRegistrar::new(OwnerGrantPolicy::new(PgBotsRepo::new(db.clone())));
    let document_repo = PgDocumentRepo::new(db.clone(), owned_entity_registrar.clone());
    let cloudfront_config = CloudFrontConfig {
        signing_mode: std::sync::Arc::new(documents_outbound::signing_mode::CloudFrontSigningMode),
        distribution_url: config
            .document_storage_service_cloudfront_distribution_url
            .as_ref()
            .to_string(),
        signer_public_key_id: config
            .document_storage_service_cloudfront_signer_public_key_id
            .as_ref()
            .to_string(),
        signer_private_key: config
            .document_storage_service_cloudfront_signer_private_key
            .as_ref()
            .to_string(),
        presigned_url_expiry_seconds: config.document_storage_service_presigned_url_expiry_seconds,
        browser_cache_expiry_seconds: config
            .document_storage_service_presigned_url_browser_cache_expiry_seconds,
    };
    let s3_upload_adapter = S3UploadUrlAdapter::new(
        macro_aws_config::s3_client().await,
        config.document_storage_bucket.as_ref(),
        config.docx_document_upload_bucket.as_ref(),
    );
    let markdown_initializer =
        documents_outbound::markdown_init::LexicalSyncMarkdownInitializer::detached(
            documents_outbound::clients::LexicalDocuments::new(lexical_client.as_ref().clone()),
            documents_outbound::clients::SyncServiceDocuments::new(
                sync_service_client.as_ref().clone(),
            ),
        );

    let connection_gateway = Arc::new(ConnectionGatewayImpl::new(conn_gateway_client.clone()));

    let access_requests_repo =
        Arc::new(access_requests_outbound::postgres::PgRequestRepository::new(db.clone()));
    let access_requests_service =
        Arc::new(access_requests_core::service::AccessRequestService::new(
            access_requests_repo.clone(),
            entity_access_service.clone(),
            access_requests_core::ports::SystemClock,
        ));
    consumer_tracker.spawn(access_requests_inbound::dispatch::run(
        access_requests_repo,
        crate::outbound::access_requests::AccessRequestDelivery {
            withdrawal: Arc::new(notification_outbound::withdrawal::PgNotificationWithdrawal(
                db.clone(),
            )),
            ingress: notification_ingress_service.clone(),
            reader: graphql_notification_reader.clone(),
            connection: connection_gateway.clone(),
        },
        consumer_cancellation_token.clone(),
    ));

    let connection_service =
        ConnectionServiceImpl::new(entity_access_service.clone(), connection_gateway.clone());

    let entity_access_management_service =
        entity_access_management_core::service::EntityAccessManagementServiceImpl::new(
            entity_access_management_outbound::PgRepository::new(db.clone()),
        );

    let chat_mutation_service = Arc::new(
        ai_chat_core::service::ChatServiceImpl::new_without_tools(
            ai_chat_outbound::postgres::PgChatRepo::new(db.clone(), owned_entity_registrar.clone()),
            entity_access_management_service.clone(),
        )
        .with_event_broker(macro_event_broker.clone()),
    );

    let project_service = Arc::new(ProjectServiceImpl::new(
        PgProjectRepo::new(db.clone(), owned_entity_registrar.clone()),
        S3ProjectUploadAdapter::new(
            macro_aws_config::s3_client().await,
            config.document_storage_bucket.as_ref(),
            config.docx_document_upload_bucket.as_ref(),
            config.upload_staging_bucket.as_ref(),
        ),
        DynamoBulkUploadAdapter::new(dynamodb_client.clone()),
        ShaCountAdapter::new(Redis::new(redis_client.clone())),
        entity_access_management_service.clone(),
        SqsProjectSearchIndexer::new(Arc::new(sqs_client.clone()), macro_event_broker.clone()),
        crate::outbound::filed_items::FiledItemsUnfilerAdapter::new(db.clone()),
        if cfg!(feature = "local") {
            Some(uuid::uuid!("d50676e2-0a12-4c62-bc07-4b1cb6d8e9bc"))
        } else {
            None
        },
        macro_event_broker.clone(),
    ));

    let office_s3_client = macro_aws_config::s3_client().await;
    let office_runtime = Arc::new(office_runtime_core::OfficeDocumentRuntime::with_executor(
        office_runtime_outbound::DocumentsCoreOfficeRepo::new(PgDocumentRepo::new(
            db.clone(),
            owned_entity_registrar.clone(),
        )),
        office_runtime_outbound::S3LegacyOfficeArchive::new(
            db.clone(),
            office_s3_client.clone(),
            config.document_storage_bucket.to_string(),
        ),
        office_runtime_outbound::SyncServiceOfficeRoom::with_migration_jwt_secret(
            sync_service_client.as_ref().clone(),
            config.document_permission_jwt.as_ref().to_string(),
        ),
        office_assets_core::OfficeAssetOrchestrator::new(
            office_assets_outbound::DocumentS3AssetBlobStore::new(
                office_s3_client.clone(),
                config.document_storage_bucket.to_string(),
            ),
        ),
        office_runtime_outbound::TokioBlockingComputeExecutor::default(),
    ));
    let office_word_adapter = Arc::new(office_runtime_outbound::OfficeRuntimeWordAdapter::new(
        Arc::clone(&office_runtime),
    ));
    // Presentation reads, renders and AI edits run against the live `.pptx` room.
    let office_presentation_adapter = Arc::new(
        office_runtime_outbound::OfficeRuntimePresentationAdapter::new(
            Arc::clone(&office_runtime),
            config.document_permission_jwt.as_ref(),
        ),
    );
    let document_service = Arc::new(
        DocumentServiceImpl::new(
            document_repo,
            cloudfront_config,
            documents_outbound::clients::SyncServiceDocuments::new(
                sync_service_client.as_ref().clone(),
            ),
            s3_upload_adapter,
            TaskPropertiesAdapter {
                system_properties: system_properties_service.clone(),
                properties: properties_service.clone(),
                entity_access_service: entity_access_service.clone(),
            },
            connection_service,
            entity_access_management_service.clone(),
            ForeignEntityServiceImpl::new(PgForeignEntityRepo::new(db.clone())),
            macro_event_broker.clone(),
        )
        // Sharing changes name the viewers they left out, for Soup to remove the
        // document from their lists.
        .with_audience(entity_access_service.clone())
        // Live Word documents' text and PDF export read from their unified rooms
        // via `office_runtime`.
        .with_live_word(office_word_adapter.clone()),
    );

    let foreign_entity_service = Arc::new(ForeignEntityServiceImpl::new(PgForeignEntityRepo::new(
        db.clone(),
    )));

    let github_sync_service_impl = GithubSyncServiceImpl::new(
        GithubSyncConfig {
            webhook_secret: config.github_webhook_secret_key.as_ref().to_string(),
            github_sync_app_url: config.github_sync_app_url.to_string(),
            sync_app_pem: config.github_sync_app_pem_secret_key.as_ref().to_string(),
            sync_app_client_id: config.github_sync_app_client_id.to_string(),
            sync_app_client_secret: config.github_sync_app_client_secret.to_string(),
            installation_state_secret: config.github_installation_state_secret.to_string(),
        },
        document_service.clone(),
        Arc::new(
            GithubPullRequestServiceImpl::new(
                ForeignEntityServiceImpl::new(PgForeignEntityRepo::new(db.clone())),
                PgGithubPullRequestRepo::new(db.clone()),
            )
            .with_event_publisher(
                github_pull_requests_core::broker::BrokerGithubPullRequestPublisher(
                    macro_event_broker.clone(),
                ),
            ),
        ),
        (*notification_ingress_service).clone(),
        PgGithubSyncRepo::new(db.clone()),
        GithubSyncClientImpl::default(),
        ConnectionGatewayGithubRealtime::new(conn_gateway_client.clone()),
    )
    .with_webhook_publisher(github_core::broker::BrokerGithubWebhookPublisher(
        macro_event_broker.clone(),
    ));

    let github_pull_request_index_state = PullRequestIndexRouterState {
        service: Arc::new(PullRequestIndexService::new(
            InstallationTokenConfig {
                client_id: config.github_sync_app_client_id.to_string(),
                private_key_pem: config.github_sync_app_pem_secret_key.as_ref().to_string(),
            },
            PgGithubSyncRepo::new(db.clone()),
            GithubSyncClientImpl::default(),
            GithubPullRequestServiceImpl::new(
                ForeignEntityServiceImpl::new(PgForeignEntityRepo::new(db.clone())),
                PgGithubPullRequestRepo::new(db.clone()),
            ),
        )),
        authorization_state: authorization_state.clone(),
    };

    let github_pull_request_state = GithubPullRequestRouterState::new(
        Arc::new(GithubPullRequestServiceImpl::new(
            ForeignEntityServiceImpl::new(PgForeignEntityRepo::new(db.clone())),
            PgGithubPullRequestRepo::new(db.clone()),
        )),
        entity_access_service.clone(),
        authorization_state.clone(),
    );

    let github_pull_request_changes_state = GithubPullRequestChangesRouterState::new(
        Arc::new(GithubPullRequestChangesServiceImpl::new(
            GithubPullRequestServiceImpl::new(
                ForeignEntityServiceImpl::new(PgForeignEntityRepo::new(db.clone())),
                PgGithubPullRequestRepo::new(db.clone()),
            ),
            GithubPullRequestChangesetStore::new(
                GithubPullRequestDiffClient::new(InstallationTokenService::new(
                    InstallationTokenConfig {
                        client_id: config.github_sync_app_client_id.to_string(),
                        private_key_pem: config.github_sync_app_pem_secret_key.as_ref().to_string(),
                    },
                    PgGithubSyncRepo::new(db.clone()),
                    GithubSyncClientImpl::default(),
                )),
                PgGithubPullRequestRepo::new(db.clone()),
                S3GithubPullRequestPatchStore::new(
                    macro_aws_config::s3_client().await,
                    config.github_pull_request_patch_bucket.to_string(),
                ),
            ),
        )),
        entity_access_service.clone(),
        authorization_state.clone(),
    );

    let github_pull_request_images_state = GithubPullRequestImagesRouterState::new(
        Arc::new(GithubPullRequestImagesServiceImpl::new(
            GithubPullRequestServiceImpl::new(
                ForeignEntityServiceImpl::new(PgForeignEntityRepo::new(db.clone())),
                PgGithubPullRequestRepo::new(db.clone()),
            ),
            GithubPullRequestImageClient::new(InstallationTokenService::new(
                InstallationTokenConfig {
                    client_id: config.github_sync_app_client_id.to_string(),
                    private_key_pem: config.github_sync_app_pem_secret_key.as_ref().to_string(),
                },
                PgGithubSyncRepo::new(db.clone()),
                GithubSyncClientImpl::default(),
            )),
        )),
        entity_access_service.clone(),
        authorization_state.clone(),
    );

    let foreign_entity_state = ForeignEntityRouterState::new(
        foreign_entity_service.clone(),
        entity_access_service.clone(),
        authorization_state.clone(),
    );

    // Cal.com webhooks → Meta Lead events. Both secrets are loaded here
    // (rather than on Config) to keep cal/Meta wiring colocated.
    let cal_webhook_secret = secretsmanager_client
        .get_maybe_secret_value(env, CalWebhookSecretKey::new()?)
        .await?;
    let cal_event_type_content_names_secret = secretsmanager_client
        .get_maybe_secret_value(env, CalEventTypeContentNamesKey::new()?)
        .await?;

    let meta = match env {
        Environment::Production => Some(MetaConfig {
            pixel_id: MetaPixelId::new()?.as_ref().to_string(),
            access_token: MetaAccessToken::new()?.as_ref().to_string(),
            test_event_code: MetaTestEventCode::new().map(|v| v.as_ref().to_string()),
        }),
        Environment::Develop | Environment::Local => {
            tracing::info!("skipping Meta Conversions API outside production");
            None
        }
    };
    let analytics_client = Arc::new(AnalyticsClient::new(AnalyticsClientConfig {
        google_analytics: None,
        meta,
        posthog: None,
    }));

    let cal_event_type_meta: std::collections::HashMap<u64, CalEventMeta> =
        serde_json::from_str(cal_event_type_content_names_secret.as_ref())
            .context("CalEventTypeContentNames secret must be a JSON object mapping eventTypeId (u64) to { content_name: string, value: number (USD) }")?;
    let cal_webhook_service = CalWebhookServiceImpl::new(
        CalConfig {
            webhook_secret: cal_webhook_secret.as_ref().to_string(),
            event_type_meta: cal_event_type_meta,
        },
        AnalyticsClientSink::new(analytics_client.clone()),
    );
    let cal_webhook_state = CalWebhookRouterState::new(cal_webhook_service);

    // Call service (LiveKit)
    let transcription_agent_name = config
        .livekit_transcription_agent_name
        .value()
        .map(|v| v.to_owned());

    let internal_call_secret = config.internal_call_secret.value().map(|v| v.to_owned());

    anyhow::ensure!(
        transcription_agent_name.is_none() || internal_call_secret.is_some(),
        "LIVEKIT_TRANSCRIPTION_AGENT_NAME is set but INTERNAL_CALL_SECRET is missing — \
         the transcription agent will not be able to submit transcripts"
    );
    let livekit_rtc_client = LivekitRtcClient::new(
        config.livekit_server_url.as_ref(),
        config.livekit_api_key.as_ref(),
        config.livekit_api_secret.as_ref(),
        transcription_agent_name,
    );
    let call_connection_service =
        ConnectionServiceImpl::new(entity_access_service.clone(), connection_gateway.clone());
    let call_repo = PgCallRepo::new(
        db.clone(),
        std::sync::Arc::new(channels_outbound::channel_name::PgChannelNames::new(
            db.clone(),
        )),
    );
    let egress_config = match (
        config::CallRecordingS3Bucket::new(),
        config::CallRecordingS3Region::new(),
        config::CallRecordingS3AccessKey::new(),
        config::CallRecordingS3Secret::new(),
    ) {
        (Some(bucket), Some(region), Some(access_key), Some(secret)) => {
            tracing::info!(bucket = bucket.as_ref(), "call recording enabled");
            Some(call_core::models::EgressS3Config {
                bucket: bucket.as_ref().to_string(),
                region: region.as_ref().to_string(),
                access_key: access_key.as_ref().to_string(),
                secret: secret.as_ref().to_string(),
            })
        }
        _ => None,
    };
    let recording_storage = match &egress_config {
        Some(egress_config) => {
            let cloudfront_config = RecordingCloudFrontConfig {
                distribution_url: config
                    .document_storage_service_cloudfront_distribution_url
                    .as_ref()
                    .to_string(),
                signer_public_key_id: config
                    .document_storage_service_cloudfront_signer_public_key_id
                    .as_ref()
                    .to_string(),
                signer_private_key: config
                    .document_storage_service_cloudfront_signer_private_key
                    .as_ref()
                    .to_string(),
                presigned_url_expiry_seconds: config::CALL_RECORDING_PRESIGNED_URL_EXPIRY_SECONDS,
            };
            Some(S3RecordingStorage::new(egress_config.bucket.clone(), cloudfront_config).await)
        }
        None => None,
    };
    let mut call_service_builder = CallServiceImpl::<_, _, _, _, _, _, AiCallSummarizer>::new(
        call_repo,
        livekit_rtc_client,
        call_connection_service,
        (*entity_access_service).clone(),
        (*notification_ingress_service).clone(),
        recording_storage,
        config.livekit_server_url.as_ref(),
    )
    .with_summarizer(AiCallSummarizer::new(
        ai_usage_outbound::composition::pg_recorder_with_enforcement(
            db.clone(),
            config.enable_ai_usage_enforcement,
        ),
    ));
    if let Some(secret) = internal_call_secret {
        call_service_builder = call_service_builder.with_internal_call_secret(secret);
    }
    if let Some(config) = egress_config {
        call_service_builder = call_service_builder.with_egress(config);
    }
    if let Some(base_url) = config::CallRingStatusBaseUrl::new() {
        call_service_builder =
            call_service_builder.with_ring_status_base_url(base_url.as_ref().to_owned());
    }

    // VoIP push is optional: enabled only when both env vars are present.
    // APPLE_BUNDLE_ID:           the app bundle ID (e.g. "com.macro.app.prod")
    // SNS_APNS_VOIP_PLATFORM_ARN: SNS platform app ARN for APNS_VOIP
    //
    // Option<VoipPushServiceImpl<...>> is used as the type parameter so the
    // type stays stable regardless of whether VoIP push is configured.
    let voip_sender = if let (Some(bundle_id), Some(voip_arn)) =
        (AppleBundleId::new(), SnsApnsVoipPlatformArn::new())
    {
        if voip_arn.is_empty() {
            tracing::warn!("voip push disabled: SNS_APNS_VOIP_PLATFORM_ARN is set but empty");
            None
        } else {
            let voip_repo =
                notification_outbound::repository::DbNotificationRepository::new(db.clone());
            let voip_mobile = notification_outbound::mobile::MobilePushAdapter {
                push_service: aws_sdk_sns::Client::new(&aws_config),
                apns_bundle_id: bundle_id.to_string(),
                voip_bundle_id: Some(format!("{}.voip", bundle_id.as_ref())),
            };
            tracing::info!(
                bundle_id = bundle_id.as_ref(),
                voip_arn = voip_arn.as_ref(),
                "voip push enabled"
            );
            Some(notification_core::service::VoipPushServiceImpl::new(
                voip_repo,
                voip_mobile,
            ))
        }
    } else {
        tracing::info!("voip push disabled: APPLE_BUNDLE_ID or SNS_APNS_VOIP_PLATFORM_ARN not set");
        None
    };
    let call_service_builder = call_service_builder.with_voip_push_sender(voip_sender);

    let call_root_poster = call_outbound::channel_threads::LateCallRootPoster::default();
    let call_service_builder = call_service_builder
        .with_voice_repo(PgVoiceRepo::new(db.clone()))
        .with_event_broker(macro_event_broker.clone());

    // The provider and the provisioner share one signer: one KMS key and issuer
    // for every OpenBao login. Until a vault's `macro-provisioner` mount is
    // bootstrapped with that key, provisioner logins are denied and setups stay
    // `setting_up` for the resume worker to retry.
    let (passwords_provider, passwords_setup): (
        Arc<dyn passwords_core::ports::SecretProvider>,
        Arc<dyn passwords_core::ports::VaultSetup>,
    ) = match passwords_outbound::openbao::settings::openbao_settings(
        config.openbao_address.value(),
        config.passwords_jwt_issuer.value(),
        config.passwords_jwt_kms_key_id.value(),
        matches!(config.environment, Environment::Local),
    )? {
        None => (
            Arc::new(passwords_outbound::openbao::UnavailableProvider),
            Arc::new(passwords_outbound::vault_setup::NoVaultSetup),
        ),
        Some(settings) => {
            let signer = Arc::new(passwords_outbound::openbao::signer::LoginSigner::new(
                settings.issuer.to_owned(),
                Arc::new(
                    passwords_outbound::openbao::signer::KmsJwtSigner::from_aws_config(
                        &aws_config,
                        settings.key,
                    )?,
                ),
            ));
            (
                Arc::new(
                    passwords_outbound::openbao::OpenBaoProvider::new(
                        settings.address.to_owned(),
                        signer.clone(),
                    )
                    .map_err(|_| anyhow::anyhow!("invalid Passwords OpenBao configuration"))?,
                ),
                Arc::new(
                    passwords_outbound::vault_setup::OpenBaoVaultSetup::new(
                        settings.address.to_owned(),
                        signer,
                    )
                    .map_err(|_| anyhow::anyhow!("invalid Passwords OpenBao configuration"))?,
                ),
            )
        }
    };
    let (passwords_availability, passwords_agent_availability): (
        Arc<dyn passwords_core::ports::Availability>,
        Arc<dyn passwords_core::agent::ports::AgentAvailability>,
    ) = {
        let availability = Arc::new(passwords_outbound::availability::PasswordAvailability {
            flags: flags.clone(),
            provider_configured: config.openbao_address.value().is_some(),
        });
        (availability.clone(), availability)
    };
    // Time tracking writes need `enable-time-tracking` for the caller.
    let time_tracking_rollout: Arc<dyn time_tracking_core::ports::TimeTrackingRollout> = Arc::new(
        time_tracking_outbound::rollout::FlaggedTimeTracking(flags.clone()),
    );
    let time_tracking_service =
        Arc::new(time_tracking_core::service::TimeTrackingServiceImpl::new(
            time_tracking_outbound::pg_time_repo::PgTimeTrackingRepository::new(db.clone()),
            entity_access_service.clone(),
            time_tracking_rollout,
            time_tracking_outbound::kafka_events::BrokerTimeEntryEventPublisher::new(
                macro_event_broker.clone(),
            ),
            time_tracking_outbound::gateway_updates::GatewayTimeTrackingUpdates::new(
                conn_gateway_client.clone(),
                event_broker_tracker.clone(),
            ),
        ));
    let time_tracking_state = time_tracking_inbound::axum_router::TimeTrackingRouterState::new(
        time_tracking_service.clone(),
        entity_access_service.clone(),
        authorization_state.clone(),
    );
    // Summaries read the primary: the screens read them again after each
    // change, and the replica can lag by seconds. Exports read the replica.
    let time_report_service = Arc::new(
        time_tracking_core::report_service::TimeReportServiceImpl::new(
            time_tracking_outbound::pg_report_repo::PgTimeReportRepository::new(
                db.clone(),
                readonly_db.clone(),
            ),
            entity_access_service.clone(),
            time_tracking_outbound::project_tasks::SystemPropertyProjectTasks::new(
                system_properties_service.clone(),
            ),
        ),
    );
    let time_report_state = time_tracking_inbound::report_router::TimeReportRouterState::new(
        time_report_service.clone(),
        entity_access_service.clone(),
        authorization_state.clone(),
    );

    let passwords_repository = Arc::new(
        passwords_outbound::postgres::PgRepository::new(db.clone())
            .map_err(|_| anyhow::anyhow!("invalid Passwords database pool capacity"))?,
    );
    let passwords_state = passwords_inbound::router::PasswordRouterState {
        service: Arc::new(passwords_core::service::PasswordService {
            repository: passwords_repository.clone(),
            provider: passwords_provider,
            availability: passwords_availability,
            setup: passwords_setup,
            changes: Arc::new(
                crate::outbound::passwords_vault_changes::KafkaVaultChanges {
                    broker: macro_event_broker.clone(),
                },
            ),
        }),
        authorization: authorization_state.clone(),
    };
    let passwords_agent_state = passwords_inbound::agent_router::AgentRouterState {
        service: Arc::new(passwords_core::agent::service::AgentVaultService {
            vault: passwords_state.service.clone(),
            agents: passwords_repository.clone(),
            requests: passwords_repository,
            channels: Arc::new(crate::outbound::passwords_channels::PgAgentChannels {
                pool: db.clone(),
            }),
            directory: Arc::new(
                crate::outbound::agent_directory::AdmittedAgentDirectory::new(
                    team_agents_core::admission::AgentAdmission::new(
                        team_agents_outbound::pg_team_agents_repo::PgTeamAgentsRepo::new(
                            db.clone(),
                        ),
                        hosted_runtimes_outbound::pg::PgComputerAgents::new(db.clone()),
                        agent_credentials::rollout::PgAgentCreators::new(db.clone()),
                    ),
                ),
            ),
            availability: passwords_agent_availability,
            events: Arc::new(crate::outbound::passwords_access::PasswordAccessDelivery {
                ingress: notification_ingress_service.clone(),
                broker: macro_event_broker.clone(),
            }),
            clock: Arc::new(chrono::Utc::now),
        }),
        authorization: authorization_state.clone(),
    };
    consumer_tracker.spawn(crate::passwords_cleanup::run(
        passwords_state.service.clone(),
        passwords_agent_state.service.clone(),
        consumer_cancellation_token.clone(),
    ));
    consumer_tracker.spawn(crate::passwords_cleanup::deliver_credential_requests(
        passwords_agent_state.service.clone(),
        consumer_cancellation_token.clone(),
    ));
    let agent_approvals_state = agent_approvals_inbound::router::ApprovalRouterState {
        service: Arc::new(agent_approvals_core::service::AgentApprovalService {
            repository: Arc::new(
                agent_approvals_outbound::postgres::PgApprovalRepository::new(db.clone()),
            ),
            agents: Arc::new(crate::outbound::agent_approvals::AdmittedApprovalAgents {
                admission: team_agents_core::admission::AgentAdmission::new(
                    team_agents_outbound::pg_team_agents_repo::PgTeamAgentsRepo::new(db.clone()),
                    hosted_runtimes_outbound::pg::PgComputerAgents::new(db.clone()),
                    agent_credentials::rollout::PgAgentCreators::new(db.clone()),
                ),
            }),
            channels: Arc::new(crate::outbound::agent_approvals::PgApprovalChannels {
                pool: db.clone(),
            }),
            events: Arc::new(agent_approvals_outbound::broker::BrokerApprovalEvents::new(
                macro_event_broker.clone(),
            )),
            clock: Arc::new(chrono::Utc::now),
        }),
        authorization: authorization_state.clone(),
    };
    consumer_tracker.spawn(crate::agent_approvals_delivery::run(
        agent_approvals_state.service.clone(),
        consumer_cancellation_token.clone(),
    ));
    consumer_tracker.spawn(crate::passwords_cleanup::resume_vault_setup(
        passwords_state.service.clone(),
        consumer_cancellation_token.clone(),
    ));
    consumer_tracker.spawn(crate::status_catalog_repoints::run(
        properties_core::status_repoints::StatusRepointService::new(
            properties_outbound::status_catalogs::PgStatusRepointRepository::new(db.clone()),
        ),
        db.clone(),
        consumer_cancellation_token.clone(),
    ));
    consumer_tracker.spawn(crate::released_attachments::run(
        documents_core::released_attachments::ReleasedAttachmentService::new(
            documents_outbound::pg_released_attachments::PgReleasedAttachmentRepo::new(db.clone()),
            macro_event_broker.clone(),
        ),
        db.clone(),
        consumer_cancellation_token.clone(),
    ));
    let call_service_builder = call_service_builder.with_channel_threads(Arc::new(
        call_outbound::channel_threads::MessageChannelThreads::new(call_root_poster.clone()),
    ));
    let search_term_matching: Arc<dyn search_service_core::term_matching::TermMatchingRollout> =
        Arc::new(
            search_service_outbound::term_matching::FlaggedTermMatching::new(
                flags.clone(),
                flag_refresh,
            ),
        );
    let call_public_rate_limiter = RateLimitServiceImpl {
        repo: RedisRateLimitAdapter {
            redis: redis_client.clone(),
        },
    };
    let sync_stream_budget = RedisRateLimitAdapter {
        redis: redis_client
            .get_connection_manager_lazy(redis::aio::ConnectionManagerConfig::new())
            .context("failed to configure the sync stream budget's redis connection")?,
    };
    let call_service = Arc::new(call_service_builder.with_start_limiter(
        call_inbound::axum_router::RateLimitedCallStarts(call_public_rate_limiter.clone()),
    ));

    consumer_tracker.spawn({
        let service = call_service.clone();
        let cancellation_token = consumer_cancellation_token.clone();
        async move {
            cancellation_token
                .run_until_cancelled(call_inbound::stale_call_sweeper::run_stale_call_sweeper(
                    service,
                    call_inbound::stale_call_sweeper::SWEEP_INTERVAL,
                ))
                .await;
        }
    });

    let call_state = CallRouterState::new(
        call_service.clone(),
        entity_access_service.clone(),
        authorization_state.clone(),
    );
    let call_webhook_state = WebhookRouterState::new(call_service.clone());

    let webhook_repository = webhook_outbound::PgRepository::new(db.clone());
    let webhook_endpoint_scheme_policy = if matches!(env, Environment::Local) {
        webhook_core::models::WebhookEndpointSchemePolicy::HttpAndHttps
    } else {
        webhook_core::models::WebhookEndpointSchemePolicy::HttpsOnly
    };
    let webhook_http_client =
        webhook_outbound::ReqwestWebhookDeliveryClient::new_with_endpoint_scheme_policy(
            webhook_endpoint_scheme_policy,
        )
        .context("failed to create webhook HTTP client")?;
    let webhook_service =
        webhook_core::service::WebhookServiceImpl::new_with_endpoint_scheme_policy(
            webhook_repository.clone(),
            webhook_http_client.clone(),
            webhook_endpoint_scheme_policy,
            macro_event_broker.clone(),
        );
    let webhook_rate_limiter = RateLimitServiceImpl {
        repo: RedisRateLimitAdapter {
            redis: redis_client.clone(),
        },
    };
    let webhook_state = webhook_inbound::axum_router::WebhookRouterState::new(
        webhook_service,
        webhook_rate_limiter,
        authorization_state.clone(),
    );

    let contacts_service = Arc::new(contacts_core::service::ContactsDomainService {
        repository: contacts_outbound::repository::DbContactsRepository::new(db.clone()),
        notifier: None::<contacts_outbound::gateway::ConnectionGatewayNotifier>,
    });
    let contact_lists = Arc::new(contacts_outbound::repository::DbContactsRepository::new(
        db.clone(),
    ));
    // Each viewer's `people` rows, GraphQL directory and SSE contact audience
    // come from the legacy graph or the list-aware tables, by the per-viewer
    // `contacts-list-reads` flag; a failed flag read means the legacy graph.
    let contact_reads = Arc::new(contacts_core::list_reads::FlaggedContactReads::new(
        contacts_service,
        contact_lists.clone(),
        contacts_core::list_reads::ContactListReads::new(flags.clone()).with_refresh(flag_refresh),
    ));
    // MCP Events subscriptions: AHS compiles the filter and encrypts the
    // signing secret; this service verifies endpoints and delivers,
    // decrypting with the key id the ciphertext names. The event stream
    // service matches events and queues the deliveries.
    let mcp_subscription_repository =
        webhook_outbound::PgMcpSubscriptionRepository::new(db.clone());
    let mcp_secret_cipher =
        webhook_outbound::KmsMcpSecretCipher::reader(macro_kms::AwsKms::new(&aws_config));
    // `enable-mcp-events` gates subscribing and every delivery, so turning a
    // user off also stops their existing subscriptions.
    let mcp_events_rollout =
        webhook_outbound::FlaggedMcpEvents::new(flags.clone()).with_refresh(flag_refresh);
    let mcp_subscription_state = webhook_inbound::mcp_router::McpSubscriptionRouterState::new(
        webhook_core::mcp::service::McpEventSubscriptionServiceImpl::new(
            mcp_subscription_repository.clone(),
            webhook_http_client.clone(),
            mcp_secret_cipher.clone(),
            webhook_outbound::RateLimitedMcpVerifications(RateLimitServiceImpl {
                repo: RedisRateLimitAdapter {
                    redis: redis_client.clone(),
                },
            }),
            mcp_events_rollout.clone(),
        ),
        authorization_state.clone(),
    );
    let mcp_event_delivery_service = webhook_core::mcp::service::McpEventDeliveryServiceImpl::new(
        mcp_subscription_repository.clone(),
        mcp_secret_cipher,
        webhook_http_client.clone(),
        mcp_events_rollout,
    );
    consumer_tracker.spawn(crate::mcp_subscription_sweep::run(
        webhook_core::mcp::service::McpSubscriptionSweeper::new(mcp_subscription_repository),
        consumer_cancellation_token.clone(),
    ));
    let webhook_delivery_repository =
        webhook_outbound::PgWebhookDeliveryRepository::new(db.clone());
    let webhook_delivery_service = webhook_core::delivery::WebhookEventDeliveryServiceImpl::new(
        webhook_delivery_repository,
        webhook_http_client,
    );
    let webhook_worker = webhook_inbound::worker::WebhookEventWorker::new(
        webhook_event_queue,
        webhook_delivery_service,
    )
    .with_mcp_delivery(mcp_event_delivery_service);
    let webhook_worker_task = tokio::spawn(async move {
        tracing::info!("starting webhook event worker");
        webhook_worker.run().await;
    });
    tokio::spawn(async move {
        match webhook_worker_task.await {
            Ok(()) => tracing::error!("webhook event worker exited unexpectedly"),
            Err(error) => {
                tracing::error!(error = ?error, "webhook event worker exited unexpectedly");
            }
        }
    });

    let (timeline_publisher, timeline_delivery) = crate::service::activity::TimelinePublisher::new(
        conn_gateway_client.clone(),
        messages_outbound::connection_gateway::ConnectionGatewayMessages(Arc::new(
            conn_gateway_client.clone(),
        )),
        messages_outbound::entity_access_audience::EntityAccessMessageAudience(
            (*entity_access_service).clone(),
        ),
        crate::service::activity::ChannelParticipants(PgChannelsRepo::new(db.clone())),
    );
    consumer_tracker.spawn({
        let cancellation_token = consumer_cancellation_token.clone();
        async move {
            tokio::select! {
                _ = cancellation_token.cancelled() => {},
                _ = timeline_delivery => {},
            }
        }
    });
    let activity_consumer_brokers = config.kafka_brokers.as_ref().to_string();
    let editing_activity = Arc::new(
        documents_outbound::editing_activity::RedisEditingActivityStore::new(redis_client.clone()),
    );
    consumer_tracker.spawn({
        let cancellation_token = consumer_cancellation_token.clone();
        let activity_repo = activity_outbound::pg_activity_repo::PgActivityRepo::new(db.clone());
        let activity_realtime = activity_core::announcements::ActivityAnnouncements::new(
            activity_outbound::kafka_activity_realtime::KafkaActivityRealtimePublisher::new(
                macro_event_broker.clone(),
            ),
            crate::service::activity::EntityAccessActivityAudience::new(
                entity_access_service.clone(),
            ),
        );
        async move {
            let consumer = activity_inbound::kafka_consumer::ActivityConsumer::<
                _,
                crate::service::activity::ActivitySourceEvent,
                _,
                _,
            >::new(
                activity_repo,
                move |event| {
                    let editing_activity = editing_activity.clone();
                    async move {
                        crate::service::activity::ingest(event, editing_activity.as_ref()).await
                    }
                },
                (activity_realtime, timeline_publisher),
            );
            loop {
                if cancellation_token.is_cancelled() {
                    break;
                }

                tracing::info!("starting activity consumer");
                let result = consumer
                    .run(&activity_consumer_brokers, cancellation_token.cancelled())
                    .await;

                if cancellation_token.is_cancelled() {
                    break;
                }

                match result {
                    Ok(()) => tracing::error!("activity consumer exited unexpectedly"),
                    Err(error) => {
                        tracing::error!(error = ?error, "activity consumer exited unexpectedly");
                    }
                }

                tokio::select! {
                    biased;
                    _ = cancellation_token.cancelled() => break,
                    _ = tokio::time::sleep(Duration::from_secs(5)) => {}
                }
            }
        }
    });

    // Releases the planned sessions of a task set to Completed or Canceled.
    let task_close_brokers = config.kafka_brokers.as_ref().to_string();
    consumer_tracker.spawn({
        let cancellation_token = consumer_cancellation_token.clone();
        let sessions = time_tracking_service.clone();
        async move {
            loop {
                let result = time_tracking_inbound::task_close_consumer::run_task_close_consumer(
                    &task_close_brokers,
                    sessions.as_ref(),
                    cancellation_token.cancelled(),
                )
                .await;
                if cancellation_token.is_cancelled() {
                    break;
                }
                match result {
                    Ok(()) => {
                        tracing::error!("planned session release consumer exited unexpectedly")
                    }
                    Err(error) => tracing::error!(
                        error = ?error,
                        "planned session release consumer exited unexpectedly"
                    ),
                }
                tokio::select! {
                    biased;
                    _ = cancellation_token.cancelled() => break,
                    _ = tokio::time::sleep(Duration::from_secs(5)) => {}
                }
            }
        }
    });

    // Links archived calls to the CRM records of the people on them.
    let crm_call_link_brokers = config.kafka_brokers.as_ref().to_string();
    consumer_tracker.spawn({
        let cancellation_token = consumer_cancellation_token.clone();
        let consumer = crm_inbound::call_archived::CallArchivedConsumer::new(
            crm_core::call_links::CallRecordLinker::new(
                call_core::service::CallRecordQueryServiceImpl::new(PgCallRepo::new(db.clone(), std::sync::Arc::new(channels_outbound::channel_name::PgChannelNames::new(db.clone())))),
                crm_outbound::call_link::PgCallCrmLinker::new(
                    db.clone(),
                    (*system_properties_service).clone(),
                ),
            ),
        );
        async move {
            loop {
                if cancellation_token.is_cancelled() {
                    break;
                }

                tracing::info!("starting CRM call-link consumer");
                let result = consumer
                    .run(&crm_call_link_brokers, cancellation_token.cancelled())
                    .await;

                if cancellation_token.is_cancelled() {
                    break;
                }

                match result {
                    Ok(()) => tracing::error!("CRM call-link consumer exited unexpectedly"),
                    Err(error) => {
                        tracing::error!(error = ?error, "CRM call-link consumer exited unexpectedly");
                    }
                }

                tokio::select! {
                    biased;
                    _ = cancellation_token.cancelled() => break,
                    _ = tokio::time::sleep(Duration::from_secs(5)) => {}
                }
            }
        }
    });

    let call_internal_state = InternalCallRouterState::new(call_service.clone());

    // Create the SQS worker for delete document processing before config is moved.
    #[cfg(feature = "delete_document_worker")]
    let delete_document_worker = sqs_worker::SQSWorker::new(
        aws_sdk_sqs::Client::new(&aws_config),
        document_delete_queue.to_string(),
        config.queue_max_messages,
        config.queue_wait_time_seconds,
    );

    let sqs_client = Arc::new(sqs_client);
    let conn_gateway_client = Arc::new(conn_gateway_client);

    // Pushes each created, renamed, re-pictured or deleted bot to the people
    // who see it, so open views show its current name and picture.
    let bot_profile_brokers = config.kafka_brokers.as_ref().to_string();
    consumer_tracker.spawn({
        let cancellation_token = consumer_cancellation_token.clone();
        let consumer = bots_inbound::profile_consumer::BotProfileConsumer::new(
            bots_core::profile_fanout::BotProfileFanout::new(
                PgBotsRepo::new(db.clone()),
                bots_outbound::connection_gateway_profiles::ConnectionGatewayBotProfilePublisher::new(
                    conn_gateway_client.clone(),
                ),
            ),
        );
        async move {
            loop {
                if cancellation_token.is_cancelled() {
                    break;
                }

                tracing::info!("starting bot profile push consumer");
                let result = consumer
                    .run(&bot_profile_brokers, cancellation_token.cancelled())
                    .await;

                if cancellation_token.is_cancelled() {
                    break;
                }

                match result {
                    Ok(()) => tracing::error!("bot profile push consumer exited unexpectedly"),
                    Err(error) => {
                        tracing::error!(error = ?error, "bot profile push consumer exited unexpectedly");
                    }
                }

                tokio::select! {
                    biased;
                    _ = cancellation_token.cancelled() => break,
                    _ = tokio::time::sleep(Duration::from_secs(5)) => {}
                }
            }
        }
    });

    // MacroConfig reads the shared OPENAI_API_KEY from Doppler's APP_SECRETS_JSON
    // or the local environment. Validate once before constructing consumers.
    let openai_api_key = config.openai_api_key.as_ref().to_owned();
    anyhow::ensure!(
        !openai_api_key.trim().is_empty(),
        "OpenAI API key is required for task dedup embeddings and dictation",
    );
    let cohere_api_key = config.cohere_api_key.as_ref().to_owned();
    anyhow::ensure!(
        !cohere_api_key.trim().is_empty(),
        "Cohere API key is required for task dedup reranking",
    );
    let dictation_state = dictation_inbound::axum_router::DictationRouterState::new(
        dictation_core::DictationServiceImpl::new(
            dictation_outbound::WhisperTranscriber::new(
                &config.openai_api_key,
                &config.whisper_api_base,
                &config.whisper_model,
            )?,
            dictation_outbound::SymphoniaRecordingInspector,
            ai_usage_outbound::composition::pg_recorder_with_enforcement(
                db.clone(),
                config.enable_ai_usage_enforcement,
            ),
        ),
        RateLimitServiceImpl {
            repo: RedisRateLimitAdapter {
                redis: redis_client.clone(),
            },
        },
        authorization_state.clone(),
    );
    let task_dedup_service: Arc<dyn TaskDuplicateDetection> = Arc::new(TaskDedupService::new(
        TextEmbedding3Small::new(openai_api_key),
        PgTaskVectorDb::new(db.clone()),
        CohereReranker::new(cohere_api_key),
        Arc::new(AgentDuplicateJudge::new(
            ai_usage_outbound::composition::pg_recorder_with_enforcement(
                db.clone(),
                config.enable_ai_usage_enforcement,
            ),
        )),
        Arc::new(ConnectionGatewayTaskDedupNotifier::new(
            conn_gateway_client.clone(),
        )),
        Arc::new(PgTaskMatchRepo::new(db.clone())),
    ));
    let channels_repo = PgChannelsRepo::new(db.clone());
    // Built-in agents read the same committed-post stream as hosted and
    // external agents, for channel and document posts alike, so the channel
    // side effects no longer carry their own trigger queue.
    let (bot_trigger_sender, bot_trigger_receiver) = tokio::sync::mpsc::unbounded_channel();

    let channel_side_effects = ChannelSideEffectService::new(
        PgChannelSideEffectContext::new(db.clone()),
        ConnectionGatewayChannelRealtimePublisher::new(conn_gateway_client.clone()),
        NotificationChannelSender::new(notification_ingress_service.clone()).with_completion(
            NotificationReaderCompletion::new(
                graphql_notification_reader.clone(),
                Arc::new(notification_outbound::withdrawal::PgNotificationWithdrawal(
                    db.clone(),
                )),
            ),
        ),
        ContactsChannelDispatcher::new(Arc::new(contacts_core::list_writes::ListWritesGate {
            inner: contacts_core::service::SqsContactsIngress {
                queue: contacts_ingress.queue.clone(),
            },
            writes: contacts_core::list_writes::ContactListWrites::new(
                Some(flags.clone()),
                flag_refresh,
            ),
        })),
    )
    .with_macro_event_broker(macro_event_broker.clone());

    let channels_service = Arc::new(
        ChannelServiceImpl::with_dependencies(
            channels_repo.clone(),
            SpawnedChannelEventDispatcher::new(channel_side_effects.clone()),
            PgChannelReferenceSharePermissions::new(db.clone(), entity_access_service.clone()),
        )
        .with_agent_direct_messages(Arc::new(channels_core::agent_dm::AgentDmService::new(
            channels_repo,
            outbound::agent_dm_authorizer::BotServiceDmAuthorizer(bots_service.clone()),
            SpawnedChannelEventDispatcher::new(channel_side_effects.clone()),
        )))
        .with_comment_parent_access(Arc::new(
            channels_outbound::entity_access_comment_parents::EntityAccessCommentParents::new(
                entity_access_service.clone(),
            ),
        ))
        .with_picture_files(
            channels_outbound::static_file_pictures::StaticFileChannelPictures::new(
                static_file_service_client::StaticFileServiceClient::new(
                    config.internal_api_key.to_string(),
                    StaticFileServiceUrl::new()?.to_string(),
                ),
            ),
        ),
    );

    // One message implementation for channels and documents. Committed changes fan
    // out to the broker, the local agent queue, and the parent's own delivery: channel
    // messages keep their notifications, activity, and sharing side effects and send
    // the common `message_update` payload; document discussions get the common
    // payload and document comment notifications.
    let message_realtime = messages_outbound::connection_gateway::ConnectionGatewayMessages(
        conn_gateway_client.clone(),
    );
    let discussion_delivery = messages_core::delivery::DiscussionDelivery::new(
        messages_outbound::pg_discussion_context::PgDiscussionContext(db.clone())
            .with_initiatives(
                project_outbound::InitiativeMessageParentReader::new(
                    project_outbound::PgInitiativeRepo::new(db.clone()),
                ),
                properties_service.clone(),
            )
            .with_crm(crm_outbound::lookup::PgCrmParentReader::new(db.clone())),
        messages_outbound::entity_access_audience::EntityAccessMessageAudience(
            (*entity_access_service).clone(),
        ),
        message_realtime.clone(),
        messages_outbound::notification_sender::MessageNotificationSender(
            notification_ingress_service.clone(),
        ),
    )
    .with_sharing(messages_outbound::pg_discussion_context::PgDiscussionContext(db.clone()));
    let annotation_service = Arc::new(messages_core::annotations::AnnotationService::new(
        messages_outbound::pg_annotation_repo::PgAnnotationRepository(db.clone()),
        (*entity_access_service).clone(),
        discussion_delivery.clone(),
    ));
    let channel_delivery = channels_core::message_delivery::ChannelMessageDelivery::new(
        PgChannelsRepo::new(db.clone()),
        SpawnedChannelEventDispatcher::new(channel_side_effects.clone()),
        PgChannelReferenceSharePermissions::new(db.clone(), entity_access_service.clone()),
        message_realtime,
        channels_outbound::pg_agent_creations::PgAgentCreations::new(db.clone()),
    );
    let message_service = Arc::new(
        messages_core::service::MessageService::new(
            messages_outbound::pg_message_repo::PgMessageRepository::new(db.clone())
                .with_initiatives(project_outbound::InitiativeMessageParentReader::new(
                    project_outbound::PgInitiativeRepo::new(db.clone()),
                ))
                .with_crm(crm_outbound::lookup::PgCrmParentReader::new(db.clone())),
            messages_core::effects::MessageEffects::new(
                messages_outbound::broker::BrokerMessagePublisher::new(macro_event_broker.clone()),
                channel_bots_outbound::conversation::LocalBotPublisher::new(bot_trigger_sender),
                messages_core::delivery::ParentMessagePublisher::new(
                    channel_delivery,
                    discussion_delivery,
                ),
            ),
        )
        .with_activity(activity_outbound::pg_activity_repo::PgActivityRepo::new(
            db.clone(),
        ))
        .with_group_recipients(channels_core::group_mentions::ChannelGroupRecipients(
            PgChannelsRepo::new(db.clone()),
        ))
        .with_mention_extractor(lexical_mention_extractor::LexicalMentionExtractor::new(
            lexical_client.clone(),
        ))
        .with_references(
            messages_outbound::entity_access_audience::EntityAccessMessageReferences(
                (*entity_access_service).clone(),
            ),
        )
        .with_media_sizes(
            messages_outbound::static_media_sizes::StaticFileMediaSizes::new(
                static_file_service_client::StaticFileServiceClient::with_timeout(
                    config.internal_api_key.to_string(),
                    StaticFileServiceUrl::new()?.to_string(),
                    std::time::Duration::from_secs(10),
                ),
            ),
        ),
    );
    let message_commands: Arc<dyn messages_core::api::MessageCommands> = message_service.clone();
    let call_roots: Arc<dyn messages_core::api::CallRootPoster> = message_service.clone();
    if call_root_poster.set(call_roots).is_err() {
        tracing::error!("the call root poster was set twice");
    }
    let guest_chat_service = Arc::new(messages_core::service::guest_chat::GuestChatService::new(
        message_service.clone(),
        call_service.clone(),
    ));
    let messages_state = messages_inbound::axum_router::MessagesRouterState {
        service: message_service.clone(),
        access: entity_access_service.clone(),
        authorization: authorization_state.clone(),
    };

    let teammate_dms_brokers = config.kafka_brokers.as_ref().to_string();
    consumer_tracker.spawn({
        let cancellation_token = consumer_cancellation_token.clone();
        let channels = (*channels_service).clone();
        async move {
            loop {
                if cancellation_token.is_cancelled() {
                    break;
                }

                tracing::info!("starting teammate DM consumer");
                let result = channels_inbound::teammate_dms_consumer::run_teammate_dms_consumer(
                    &teammate_dms_brokers,
                    channels.clone(),
                    cancellation_token.cancelled(),
                )
                .await;

                if cancellation_token.is_cancelled() {
                    break;
                }

                match result {
                    Ok(()) => tracing::error!("teammate DM consumer exited unexpectedly"),
                    Err(error) => {
                        tracing::error!(
                            error = ?error,
                            "teammate DM consumer exited unexpectedly"
                        );
                    }
                }

                tokio::select! {
                    biased;
                    _ = cancellation_token.cancelled() => break,
                    _ = tokio::time::sleep(Duration::from_secs(5)) => {}
                }
            }
        }
    });

    let user_picture_brokers = config.kafka_brokers.as_ref().to_string();
    let user_picture_fanout = Arc::new(
        contacts_core::service::picture_fanout::UserPictureFanout::new(
            contacts_outbound::repository::DbContactsRepository::new(db.clone()),
            contacts_outbound::picture_gateway::ConnectionGatewayPictureNotifier::new(
                conn_gateway_client.clone(),
            ),
        ),
    );
    consumer_tracker.spawn({
        let cancellation_token = consumer_cancellation_token.clone();
        async move {
            loop {
                if cancellation_token.is_cancelled() {
                    break;
                }

                tracing::info!("starting user picture fan-out consumer");
                let result = contacts_inbound::user_picture_consumer::run_user_picture_consumer(
                    &user_picture_brokers,
                    user_picture_fanout.clone(),
                    cancellation_token.cancelled(),
                )
                .await;

                if cancellation_token.is_cancelled() {
                    break;
                }

                match result {
                    Ok(()) => tracing::error!("user picture fan-out consumer exited unexpectedly"),
                    Err(error) => {
                        tracing::error!(
                            error = ?error,
                            "user picture fan-out consumer exited unexpectedly"
                        );
                    }
                }

                tokio::select! {
                    biased;
                    _ = cancellation_token.cancelled() => break,
                    _ = tokio::time::sleep(Duration::from_secs(5)) => {}
                }
            }
        }
    });

    // Wire Macro AI to react to mentions with the classic in-channel chat
    // reply. The router posts replies through the channel service we just
    // built and runs the agent loop in-process with the channel-bot toolset:
    // a channel has no composer to finish a chat-deferred user tool in, so
    // calendar event creation executes directly and SendEmail is unavailable.
    // Agent sessions belong to a different bot entirely
    // (`bot_id::MACRO_NEW_BOT_ID`, served by the harness), so the two paths
    // can never answer the same mention.
    // This host holds no authentication-service key, so its counted usage is
    // settled by that service's reconciliation sweep rather than requested
    // after each completion.
    let late_bound_search = crate::rpc::search::LateBoundDssSearch::new();
    let mut macro_agent_tool_context = agent_tools::build_tool_service_context_from_env(
        db.clone(),
        event_broker_tracker.clone(),
        import_jobs.clone(),
        config.enable_ai_usage_enforcement,
        config.ai_pricing(),
        ai_usage_outbound::composition::pg_recorder_with_enforcement(
            db.clone(),
            config.enable_ai_usage_enforcement,
        ),
        connectors.as_ref().map(|composed| &composed.connectors),
        email_outbound::GmailSenderProvider::new(
            gmail_client::GmailClient::without_watch(),
            email_outbound::GmailTokenProviderImpl::lazy(redis_client.clone(), send_as_auth_client),
        ),
        &flag_settings,
        Arc::new(late_bound_search.clone()),
        Some(crm_record_changes.clone()),
    )
    .await
    .context("failed to build Macro agent tool context")?;
    // Wire the agent's SendChannelMessage tool to this service's own
    // side-effect pipeline so agent-posted messages share the exact instance
    // used by the HTTP API, including the in-process bot trigger sender (the
    // env builder wires an equivalent pipeline, but without bot triggers).
    macro_agent_tool_context.channel_tool_context =
        agent_tools::build_channel_tool_context_with_dispatcher(
            db.clone(),
            std::sync::Arc::new(SpawnedChannelEventDispatcher::new(
                channel_side_effects.clone(),
            )),
            message_service.clone(),
        );
    let macro_agent_tools = agent_tools::tools_for(agent_tools::AiHost::ChannelBot);
    let conversation_access = Arc::new(
        channel_bots_outbound::conversation::EntityAccessConversation(
            entity_access_service.clone(),
        ),
    );
    let admission = macro_agent_tool_context.admission.clone();
    // The pipeline entry and CSV routes run through the same workflows the
    // agent's pipeline tools use.
    let pipeline_workflows = macro_agent_tool_context
        .pipeline_tool_context
        .service
        .clone();
    let crm_transfer = macro_agent_tool_context
        .crm_transfer_tool_context
        .service
        .clone();
    let editing_worker = Arc::new(
        documents_outbound::editing_worker_client::ReqwestEditingWorkerClient::from_url(
            AiEditingWorkerUrl::new()?.to_string(),
        ),
    );
    let document_ai_usage = ai_usage_outbound::composition::pg_recorder_with_enforcement(
        db.clone(),
        config.enable_ai_usage_enforcement,
    );
    // Document and canvas AI edits over HTTP share the channel agent's admission.
    let document_ai_editing = Arc::new(documents_core::ai_editing::AiEditingService::new(
        editing_worker.clone(),
        admission.clone(),
        document_ai_usage.clone(),
    ));
    let rendered_images: Arc<dyn documents_core::rendered_images::RenderedImageStore> = Arc::new(
        documents_outbound::static_file_images::StaticFileRenderedImages::new(
            static_file_service_client::StaticFileServiceClient::new(
                config.internal_api_key.to_string(),
                StaticFileServiceUrl::new()?.to_string(),
            ),
        ),
    );
    let canvas_routes = documents_inbound::axum_router::CanvasRouteDeps {
        worker: editing_worker.clone(),
        admission: admission.clone(),
        recorder: document_ai_usage.clone(),
        images: rendered_images.clone(),
    };
    // The spreadsheet tools' engine, for SDK spreadsheet reads and edits.
    let document_spreadsheet = Arc::new(documents_core::spreadsheet::SpreadsheetService::new(
        document_service.clone(),
        editing_worker.clone(),
        config.document_permission_jwt.as_ref().to_string(),
    ));
    let document_spreadsheet_ai_edit =
        Arc::new(documents_core::spreadsheet::SpreadsheetAiEditService::new(
            document_service.clone(),
            editing_worker.clone(),
            config.document_permission_jwt.as_ref().to_string(),
            admission.clone(),
            document_ai_usage,
        ));
    // The file-document routes read and write what the matching AI tools do.
    let document_files = Arc::new(documents_outbound::s3_document_files::S3DocumentFiles::new(
        db.clone(),
        macro_aws_config::s3_client().await,
        config.document_storage_bucket.to_string(),
    ));
    let word_documents = Arc::new(documents_core::word_document::WordDocumentService::new(
        document_service.clone(),
        editing_worker.clone(),
        office_word_adapter,
        config.document_permission_jwt.as_ref().to_string(),
    ));
    let bot_trigger_router = channel_bots_inbound::BotTriggerRouter::new_with_admission(
        message_service.clone(),
        conversation_access.clone(),
        Arc::new(channel_bots_outbound::AgentLoopResponder::new(
            macro_agent_tool_context,
            macro_agent_tools,
        )),
        Arc::new(
            channel_bots_core::trigger_detector::MentionOrInferredDetector::new(
                message_service.clone(),
                conversation_access,
                Arc::new(channel_bots_outbound::FastModelTriggerClassifier::new(
                    ai_usage_outbound::composition::pg_recorder_with_enforcement(
                        db.clone(),
                        config.enable_ai_usage_enforcement,
                    ),
                )),
            )
            .with_admission(admission.clone()),
        ),
        Arc::new(channel_bots_outbound::CalendarTimeZones::new(Arc::new(
            calendar_events_core::service::CalendarService::new(
                calendar_events_outbound::pg::PgCalendarRepository::new(readonly_db.clone()),
            ),
        ))),
        Arc::new(channel_bots_outbound::LexicalCommentMarks::new(
            (*lexical_client).clone(),
        )),
        admission,
    );
    bot_trigger_router.spawn(bot_trigger_receiver);

    let channel_bot_webhook_state =
        bots_inbound::channel_webhook_router::ChannelBotWebhookRouterState::new(
            bots_service.clone(),
            message_commands.clone(),
            (*entity_access_service).clone(),
            authorization_state.clone(),
        );

    let slack_limits = slack_integration_core::models::ImportLimits::default();
    let slack_enabled = config.slack_import_enabled;
    let slack_service = api::context::SlackService::new(
        slack_integration_outbound::pg_slack_import_repo::PgSlackImportRepo::new(
            db.clone(),
            slack_limits,
        ),
        slack_integration_outbound::s3_storage::S3ImportStorage::new(
            macro_aws_config::s3_client().await,
            config.upload_staging_bucket.as_ref().to_owned(),
            slack_limits,
        )
        .map_err(|_| anyhow::anyhow!("invalid Slack import storage configuration"))?,
        slack_integration_outbound::import_ledger::CanonicalImportLedger::new(
            import_outbound::pg_import_repo::PgImportRepo::new(db.clone()),
        ),
        slack_integration_outbound::gateway_notifier::GatewayImportNotifier::new(
            conn_gateway_client.clone(),
        ),
        api::context::SlackAdminAuthorizer(
            entity_access_service.clone(),
            entity_access_outbound::PgAccessRepository::new(db.clone()),
        ),
        Box::new(move |_| slack_enabled),
        slack_limits,
    )?;
    let slack_state = slack_integration_inbound::axum_router::SlackRouterState {
        service: Arc::new(slack_service),
        entity_access_service: entity_access_service.clone(),
        authorization_state: authorization_state.clone(),
    };
    let external_chat_state = crate::external_chat::build(crate::external_chat::Dependencies {
        redis: redis_client.clone(),
        static_files: static_file_service_client::StaticFileServiceClient::new(
            config.internal_api_key.to_string(),
            StaticFileServiceUrl::new()?.to_string(),
        ),
        pool: db.clone(),
        access: entity_access_service.clone(),
        authorization: authorization_state.clone(),
        notifications: notification_ingress_service.clone(),
        connection_gateway: conn_gateway_client.clone(),
        tracker: consumer_tracker.clone(),
        cancellation: consumer_cancellation_token.clone(),
    });

    // Held by value here and behind an `Arc` in the router state: the impl is a
    // pool handle, so cloning is cheap and `SoupImpl` needs an owned service.
    // Additional connections for guards spanning email I/O. HTTP requests and
    // dispatch share this budget, independently of the main data pool.
    let followup_lock_capacity = match config.environment {
        Environment::Production => 32,
        Environment::Develop => 16,
        Environment::Local => 8,
    };
    let email_followups = reminders_core::email_followup::service::EmailFollowupService::new(
        PgRemindersRepo::with_followup_lock_capacity(db.clone(), followup_lock_capacity),
        email_service.clone(),
    );
    let reminders_service =
        reminders_core::email_followup::reminder_service::EmailRemindersService::new(
            email_followups.clone(),
        )
        .with_entity_access((*entity_access_service).clone());

    let entity_mentions: Arc<dyn messages_core::entity_mentions::EntityMentions> =
        Arc::new(messages_outbound::pg_entity_mentions::PgEntityMentions::new(db.clone()));
    let document_creator = documents_core::create::DocumentCreator::new(
        document_service.clone(),
        markdown_initializer,
        documents_outbound::document_bytes_upload::ReqwestDocumentBytesUploader::default(),
        documents_outbound::mention_tracker::LexicalCommsMentionTracker::new(
            entity_mentions.clone(),
            lexical_client.clone(),
        ),
    );
    // Artifacts are documents whose files live in the document bucket and
    // are served from their own origins; content tokens are signed with the
    // document permission secret under their own audience and issuer.
    let artifact_documents = crate::outbound::artifacts::DssArtifactDocuments::new(
        document_creator.clone(),
        document_service.clone(),
    );
    let office_runtime_state = office_runtime_inbound::OfficeRuntimeRouterState {
        runtime: Arc::clone(&office_runtime),
        documents: Arc::new(office_runtime_inbound::DocumentServiceLookup(
            document_service.clone(),
        )),
        access_service: entity_access_service.clone(),
        authorization_state: authorization_state.clone(),
        sync_service_jwt_secret: Arc::new(config.document_permission_jwt.as_ref().to_string()),
    };
    let artifacts_state = artifacts_inbound::axum_router::ArtifactsRouterState {
        service: Arc::new(artifacts_core::service::ArtifactService::new(
            artifacts_outbound::pg_versions::PgArtifactVersions::new(db.clone()),
            artifacts_outbound::s3_objects::S3ArtifactObjects::new(
                office_s3_client,
                config.document_storage_bucket.to_string(),
            ),
            artifact_documents.clone(),
            artifacts_outbound::flagged_rollout::FlaggedArtifacts(flags.clone()),
            artifacts_core::token::ContentTokens::new(
                config.document_permission_jwt.as_ref().as_bytes(),
            ),
            crate::outbound::artifacts::content_origins(config.environment)?,
        )),
        documents: Arc::new(artifact_documents),
        access_service: entity_access_service.clone(),
        authorization_state: authorization_state.clone(),
        non_user_owners,
    };
    // Forms' ids are their surfaces' ids, so the public surface API asks the
    // forms domain which ids are taken.
    let collab_surface_service = Arc::new(
        collab_surface_outbound::pg_collab_surface_service(
            db.clone(),
            lexical_client.as_ref().clone(),
            sync_service_client.as_ref().clone(),
            config.document_permission_jwt.as_ref().to_string(),
        )
        .with_form_ids(Arc::new(
            forms_outbound::collaborative_layout::RepositoryFormIds::new(Arc::new(
                forms_outbound::pg_forms_repo::PgFormsRepo::new(db.clone()),
            )),
        )),
    );

    let initiative_service = Arc::new(
        InitiativeServiceImpl::new(
            PgInitiativeRepo::new(db.clone()),
            initiative_description::InitiativeDescriptionSurfacesAdapter::new(
                collab_surface_service.clone(),
            ),
            Arc::new(project_outbound::resources::ProjectResources::new(
                properties_service.clone(),
                system_properties_service.clone(),
                entity_access_service.clone(),
            )),
        )
        .with_event_publisher(Arc::new(
            project_outbound::event_publisher::BrokerInitiativeEventPublisher::new(
                macro_event_broker.clone(),
            ),
        )),
    );

    // Shared by the databases router and the unified entity-mutation router.
    let databases_service = Arc::new(databases_outbound::wiring::build_service(
        db.clone(),
        entity_access_service.clone(),
        databases_outbound::gateway_event_publisher::GatewayTableEventPublisher::new(
            conn_gateway_client.as_ref().clone(),
        ),
        macro_event_broker.clone(),
    ));
    let pipeline_service = Arc::new(crm_core::pipelines::PipelineServiceImpl::new(
        crm_outbound::pipelines::PgPipelineRepo::new(
            db.clone(),
            databases_outbound::pg_cell_store::PgCellStore::new(
                db.clone(),
                properties_outbound::properties_pg_repo::PropertiesPgRepo::new(db.clone()),
            ),
        ),
        databases_service.clone(),
        entity_access_service.clone(),
        crm_outbound::companies_repo::CompaniesRepositoryImpl::new(db.clone()),
    ));

    // Gated per user; the merge publishes the property rows it rewrote.
    let merge_service = Arc::new(
        crm_core::record_merge::service::RecordMergeService::new(
            crm_outbound::record_merge::PgRecordMergeRepository::new(
                db.clone(),
                databases_service.clone(),
            ),
        )
        .with_gate(Arc::new(crm_outbound::record_merge::FlaggedMerge(
            flags.clone(),
        )))
        .with_effects(Arc::new(crm_outbound::record_merge::PropertyMergeEffects(
            macro_event_broker.clone(),
        )))
        .with_pipeline_access(Arc::new(crm_outbound::record_merge::PipelineGrants(
            entity_access_service.clone(),
        )))
        .with_reference_access(Arc::new(crm_outbound::record_merge::ReferenceGrants::new(
            db.clone(),
            entity_access_service.clone(),
        )))
        .with_notices(Arc::new(crm_outbound::record_merge::SharingNotices(
            notification_ingress_service.clone(),
        ))),
    );

    // Tells a member when an admin stops their mailbox sharing.
    let removal_service = Arc::new(
        crm_core::mailbox_removal::service::MailboxRemovalService::new(
            crm_outbound::companies_repo::CompaniesRepositoryImpl::new(db.clone()),
        )
        .with_notices(Arc::new(crm_outbound::record_merge::SharingNotices(
            notification_ingress_service.clone(),
        )))
        .with_record_changes(crm_record_changes),
    );

    let database_webhooks_service = Arc::new(database_webhooks_outbound::wiring::build_service(
        db.clone(),
        databases_service.clone(),
        entity_access_service.clone(),
    ));

    let forms_service = Arc::new(forms_outbound::wiring::build_service(
        db.clone(),
        databases_service.clone(),
        entity_access_service.clone(),
        forms_outbound::gateway_event_publisher::GatewayFormEventPublisher::new(
            conn_gateway_client.as_ref().clone(),
        ),
        macro_event_broker.clone(),
        collab_surface_service.clone(),
        static_file_service_client::StaticFileServiceClient::new(
            config.internal_api_key.to_string(),
            StaticFileServiceUrl::new()?.to_string(),
        ),
    ));

    // Individual initiative and agent-session reads preserve read-after-write
    // consistency when a newly created entity opens immediately, as does
    // realtime patch hydration, which runs right after the write it announces.
    // Ordinary lists retain the replica reader. Reuse Soup hydration so detail and
    // mutation metadata include viewer history.
    let primary_entity_soup = Arc::new(
        SoupImpl::new(
            PgSoupRepo::new(readonly_pool::ReadOnlyPool(db.clone()))
                .with_source_items_enabled(soup_source_items_enabled),
            frecency_service.clone(),
            service::email_previews::ConsistentEmailPreviewReader::new(
                ReadonlyEmailPreviewAdapter(email_service.clone()),
                ReadonlyEmailPreviewAdapter(email_service.clone()),
            ),
            ChannelListServiceImpl::new(
                PgChannelsRepo::new(db.clone()),
                PgChannelsRepo::new(db.clone()),
                frecency_storage.clone(),
            )
            .with_agent_dm_profiles(agent_dm_profiles.clone()),
            call_core::service::CallRecordQueryServiceImpl::new(PgCallRepo::new(
                db.clone(),
                std::sync::Arc::new(channels_outbound::channel_name::PgChannelNames::new(
                    db.clone(),
                )),
            )),
            crm_service.clone(),
            GithubPullRequestServiceImpl::new(
                ForeignEntityServiceImpl::new(PgForeignEntityRepo::new(db.clone())),
                PgGithubPullRequestRepo::new(db.clone()),
            ),
        )
        .with_agent_branches(
            crate::outbound::agent_working_branches::ChangesetWorkingBranches(
                agent_changes_outbound::postgres::PgChangesetRepo::new(db.clone()),
            ),
        ),
    );

    let entity_property_hydrator = Arc::new(
        databases_outbound::pg_entity_property_hydrator::PgEntityPropertyHydrator::new(db.clone()),
    );

    // SQL predicates and follow-up reads use the primary, matching the catalog
    // versions and writes; replica lag must not select stale rows for an edit.
    let sql_service = database_sql_runner_core::DatabasesSql::new(
        databases_service.clone(),
        entity_access_service.clone(),
        primary_entity_soup.clone(),
        contact_reads.clone(),
    )
    .with_entity_property_hydrator(entity_property_hydrator.clone());

    // A name typed after a search operator names the people `contactsNamedBy`
    // would, by the same per-viewer reads, run on the replica search reads.
    // The adapter keeps each answer for a minute.
    let search_people_names: Arc<dyn search_service_core::operator_names::SearchPeopleNames> =
        Arc::new(
            search_service_outbound::people_names::ContactsPeopleNames::new(Arc::new(
                contacts_core::list_reads::FlaggedContactReads::new(
                    Arc::new(contacts_core::service::ContactsDomainService {
                        repository: contacts_outbound::repository::DbContactsRepository::new(
                            readonly_db.clone(),
                        ),
                        notifier: None::<contacts_outbound::gateway::ConnectionGatewayNotifier>,
                    }),
                    Arc::new(contacts_outbound::repository::DbContactsRepository::new(
                        readonly_db.clone(),
                    )),
                    contacts_core::list_reads::ContactListReads::new(flags.clone())
                        .with_refresh(flag_refresh),
                ),
            )),
        );

    // Directory refreshes follow contacts_invalidation immediately after writes.
    // Keep membership, lists and names on the primary, matching the legacy
    // contacts read. Lists come from the list-aware tables whichever store
    // chose the contacts. The people typed text names (`contactsNamedBy`) are
    // read through the same per-viewer reads.
    let graphql_contacts_context = graphql_contacts::ContactsGraphqlContext::new(
        Arc::new(
            contacts_core::service::directory::ContactsDirectoryService::new(
                contact_reads.clone(),
                contact_lists,
                contacts_outbound::names::DbContactNames::new(db.clone()),
            ),
        ),
        contact_reads,
    );

    let favorites_service = Arc::new(FavoritesServiceImpl::new(PgFavoritesRepo::new(db.clone())));

    // REST and GraphQL lists share this reader. CRM email eligibility must
    // observe committed withdrawals/exclusions immediately; only that preview
    // leg reads the primary. Ordinary inbox lists keep using the replica.
    // `replica` is the pool the list reads, `channels` decides where the
    // page's channels come from.
    let list_soup = |replica: &PgPool, channels| {
        Arc::new(
            SoupImpl::new(
                PgSoupRepo::new(readonly_pool::ReadOnlyPool(replica.clone()))
                    .with_source_items_enabled(soup_source_items_enabled),
                frecency_service.clone(),
                service::email_previews::ConsistentEmailPreviewReader::new(
                    ReadonlyEmailPreviewAdapter(email_service.clone()),
                    readonly_email_service.clone(),
                ),
                channels,
                call_core::service::CallRecordQueryServiceImpl::new(PgCallRepo::new(
                    replica.clone(),
                    std::sync::Arc::new(channels_outbound::channel_name::PgChannelNames::new(
                        replica.clone(),
                    )),
                )),
                // The Sales views' activity edges probe every record of the scope;
                // read them from the replica, like the rest of the list. Record
                // and access reads stay on the primary.
                crm_core::service::CrmServiceImpl::new(
                    crm_outbound::companies_repo::CompaniesRepositoryImpl::new(db.clone())
                        .with_activity_edges_replica(readonly_pool::ReadOnlyPool(replica.clone())),
                    crm_outbound::no_op_resolver::NoOpCompanyMetadataResolver,
                ),
                GithubPullRequestServiceImpl::new(
                    ForeignEntityServiceImpl::new(PgForeignEntityRepo::new(replica.clone())),
                    PgGithubPullRequestRepo::new(replica.clone()),
                ),
            )
            .with_favorites(favorites_service.clone())
            .with_agent_branches(
                crate::outbound::agent_working_branches::ChangesetWorkingBranches(
                    agent_changes_outbound::postgres::PgChangesetRepo::new(replica.clone()),
                ),
            ),
        )
    };
    let replica_channels = |replica: &PgPool| {
        ChannelListServiceImpl::new(
            PgChannelsRepo::new(replica.clone()),
            PgChannelsRepo::new(replica.clone()),
            frecency_storage.clone(),
        )
        .with_agent_dm_profiles(Arc::new(
            outbound::agent_dm_authorizer::AgentDmProfileReader::new(
                PgChannelsRepo::new(replica.clone()),
                PgBotsRepo::new(replica.clone()),
            ),
        ))
    };
    let soup_service = list_soup(&readonly_db, replica_channels(&readonly_db));
    // The same lists on the sync stream's own connections, for its pages.
    let sync_stream_soup = list_soup(&sync_stream_db, replica_channels(&sync_stream_db));
    // The same lists with their channels read from the primary, where the
    // REST channel list reads them: a complete pass over the viewer's channel
    // directory (`channelReads: PRIMARY`) then never lists a channel the
    // viewer just left, or misses one just joined, while the replica lags.
    let primary_channel_soup = list_soup(
        &readonly_db,
        ChannelListServiceImpl::new(
            PgChannelsRepo::new(db.clone()),
            PgChannelsRepo::new(db.clone()),
            frecency_storage.clone(),
        )
        .with_agent_dm_profiles(agent_dm_profiles.clone()),
    );

    let websocket_notification_consumer_service =
        Arc::new(WebSocketNotificationConsumerService::new(
            NotificationTopicConsumer::<model_notifications::NotifEvent>::from_env(
                config.kafka_brokers.as_ref(),
            )
            .map_err(|error| {
                anyhow::anyhow!("failed to create WebSocket notification topic consumer: {error:?}")
            })?,
        ));
    consumer_tracker.spawn({
        let service = Arc::clone(&websocket_notification_consumer_service);
        let cancellation_token = consumer_cancellation_token.clone();
        async move {
            loop {
                let result = tokio::select! {
                    biased;
                    _ = cancellation_token.cancelled() => break,
                    result = service.run() => result,
                };

                if cancellation_token.is_cancelled() {
                    break;
                }

                let _ = result.inspect_err(|error| {
                    tracing::error!(
                        error = ?error,
                        "WebSocket notification consumer stopped"
                    );
                });

                tokio::select! {
                    biased;
                    _ = cancellation_token.cancelled() => break,
                    _ = tokio::time::sleep(Duration::from_secs(1)) => {}
                }
            }
        }
    });

    let activity_realtime_service = Arc::new(activity_core::ActivityRealtimeConsumerService::new(
        activity_inbound::activity_topic_consumer::ActivityTopicConsumer::from_env(
            config.kafka_brokers.as_ref(),
        )
        .map_err(|error| {
            anyhow::anyhow!("failed to create realtime activity topic consumer: {error:?}")
        })?,
    ));
    consumer_tracker.spawn({
        let service = Arc::clone(&activity_realtime_service);
        let cancellation_token = consumer_cancellation_token.clone();
        async move {
            loop {
                let result = tokio::select! {
                    biased;
                    _ = cancellation_token.cancelled() => break,
                    result = service.run() => result,
                };

                if cancellation_token.is_cancelled() {
                    break;
                }

                let _ = result.inspect_err(|error| {
                    tracing::error!(
                        error = ?error,
                        "realtime activity subscription consumer stopped"
                    );
                });

                tokio::select! {
                    biased;
                    _ = cancellation_token.cancelled() => break,
                    _ = tokio::time::sleep(Duration::from_secs(1)) => {}
                }
            }
        }
    });

    // Every process hears every agent mail hint published after it starts and
    // fans it out to that agent's mailbox subscribers here. Live updates are
    // best effort: a consumer that cannot be built is retried here and never
    // fails startup; subscribers read the mailbox again whenever they
    // resubscribe.
    let agent_mail_realtime = Arc::new(agent_mail_realtime_core::AgentMailRealtime::default());
    consumer_tracker.spawn({
        let service = Arc::clone(&agent_mail_realtime);
        let brokers = config.kafka_brokers.as_ref().to_string();
        let cancellation_token = consumer_cancellation_token.clone();
        async move {
            loop {
                let result =
                    match agent_mail_realtime_inbound::AgentMailTopicConsumer::from_env(&brokers) {
                        Ok(consumer) => tokio::select! {
                            biased;
                            _ = cancellation_token.cancelled() => break,
                            result = service.run(&consumer) => result,
                        },
                        Err(error) => Err(error),
                    };
                if cancellation_token.is_cancelled() {
                    break;
                }
                let _ = result.inspect_err(|error| {
                    tracing::error!(error = ?error, "agent mail hint consumer stopped");
                });
                tokio::select! {
                    biased;
                    _ = cancellation_token.cancelled() => break,
                    _ = tokio::time::sleep(Duration::from_secs(5)) => {}
                }
            }
        }
    });

    let soup_realtime_service = Arc::new(SoupRealtimeConsumerService::new(
        SoupTopicConsumer::from_env(config.kafka_brokers.as_ref()).map_err(|error| {
            anyhow::anyhow!("failed to create realtime Soup topic consumer: {error:?}")
        })?,
    ));
    consumer_tracker.spawn({
        let soup_realtime_service = Arc::clone(&soup_realtime_service);
        let cancellation_token = consumer_cancellation_token.clone();
        async move {
            loop {
                let result = tokio::select! {
                    biased;
                    _ = cancellation_token.cancelled() => break,
                    result = soup_realtime_service.run() => result,
                };

                if cancellation_token.is_cancelled() {
                    break;
                }

                let _ = result.inspect_err(|error| {
                    tracing::error!(
                        error = ?error,
                        "realtime Soup subscription consumer stopped"
                    );
                });

                tokio::select! {
                    biased;
                    _ = cancellation_token.cancelled() => break,
                    _ = tokio::time::sleep(Duration::from_secs(1)) => {}
                }
            }
        }
    });

    // Every process hears every vault hint published after it starts and
    // fans it out to that vault's GraphQL subscribers here. Live updates are
    // best effort: a consumer that cannot be built (topic metadata slow or the
    // topic not provisioned yet) is retried here and never fails startup.
    // Each start and stop of the consumer closes the open subscriptions, so
    // their readers resubscribe and re-read what they may have missed.
    let password_vault_realtime =
        Arc::new(password_realtime_core::PasswordVaultRealtime::default());
    consumer_tracker.spawn({
        let service = Arc::clone(&password_vault_realtime);
        let brokers = config.kafka_brokers.as_ref().to_string();
        let cancellation_token = consumer_cancellation_token.clone();
        async move {
            // A topic that is not provisioned yet fails every attempt: wait
            // longer each time, up to five minutes, and log it at error once.
            const FIRST_RETRY: Duration = Duration::from_secs(5);
            const LAST_RETRY: Duration = Duration::from_secs(300);
            let mut retry = FIRST_RETRY;
            let mut failures: u32 = 0;
            loop {
                let started = tokio::time::Instant::now();
                let result =
                    match password_realtime_inbound::VaultTopicConsumer::from_env(&brokers) {
                        Ok(consumer) => tokio::select! {
                            biased;
                            _ = cancellation_token.cancelled() => break,
                            result = service.run(&consumer) => result,
                        },
                        Err(error) => Err(error),
                    };
                if cancellation_token.is_cancelled() {
                    break;
                }
                // A consumer that ran for a while was healthy: start over.
                if started.elapsed() >= LAST_RETRY {
                    retry = FIRST_RETRY;
                    failures = 0;
                }
                failures += 1;
                let _ = result.inspect_err(|error| {
                    if failures == 1 {
                        tracing::error!(error = ?error, "password vault hint consumer stopped; live vault updates are off until it recovers");
                    } else {
                        tracing::warn!(error = ?error, failures, retry_secs = retry.as_secs(), "password vault hint consumer still down");
                    }
                });
                tokio::select! {
                    biased;
                    _ = cancellation_token.cancelled() => break,
                    _ = tokio::time::sleep(retry) => {}
                }
                retry = (retry * 2).min(LAST_RETRY);
            }
        }
    });

    // Reads the harness' agent session log stream through a consumer group of
    // this process' own, and fans each run out to GraphQL log subscribers.
    let agent_session_log_realtime = Arc::new(AgentSessionLogConsumerService::new(
        RedisLogStreamConsumer::connect(redis_client.clone())
            .await
            .map_err(|error| {
                anyhow::anyhow!("failed to create agent session log stream consumer: {error:?}")
            })?,
    ));
    consumer_tracker.spawn({
        let service = Arc::clone(&agent_session_log_realtime);
        let cancellation_token = consumer_cancellation_token.clone();
        async move {
            loop {
                let result = tokio::select! {
                    biased;
                    _ = cancellation_token.cancelled() => break,
                    result = service.run() => result,
                };

                if cancellation_token.is_cancelled() {
                    break;
                }

                let _ = result.inspect_err(|error| {
                    tracing::error!(
                        error = ?error,
                        "agent session log subscription consumer stopped"
                    );
                });

                tokio::select! {
                    biased;
                    _ = cancellation_token.cancelled() => break,
                    _ = tokio::time::sleep(Duration::from_secs(1)) => {}
                }
            }
            // Nothing reads this process' group once it stops.
            let _ = service.consumer().close().await.inspect_err(|error| {
                tracing::warn!(
                    error = ?error,
                    "failed to close the agent session log stream consumer group"
                );
            });
        }
    });

    // Live AI usage: every task listens for the changes usage writers and
    // the billing service announce (Postgres NOTIFY), and recomputes each of
    // its subscribers' own position from the primary.
    let ai_usage_realtime = ai_billing_outbound::composition::pg_ai_usage_realtime(
        db.clone(),
        teams_outbound::team_repo::TeamRepositoryImpl::new(db.clone()),
        config.enable_ai_usage_enforcement,
        config.ai_pricing(),
    );
    consumer_tracker.spawn({
        let service = ai_usage_realtime.clone();
        let db = db.clone();
        let cancellation_token = consumer_cancellation_token.clone();
        async move {
            loop {
                let result = tokio::select! {
                    biased;
                    _ = cancellation_token.cancelled() => break,
                    result = async {
                        let listener = ai_billing_outbound::PgUsageChangeListener::connect(&db).await?;
                        service.run(listener).await
                    } => result,
                };

                if cancellation_token.is_cancelled() {
                    break;
                }

                let _ = result.inspect_err(|error| {
                    tracing::error!(error = ?error, "ai usage change listener stopped");
                });

                tokio::select! {
                    biased;
                    _ = cancellation_token.cancelled() => break,
                    _ = tokio::time::sleep(Duration::from_secs(1)) => {}
                }
            }
        }
    });

    consumer_tracker.spawn({
        let session_repo = agent_session_outbound::postgres::PgAgentSessionRepo::new(
            db.clone(),
            owned_entity_registrar.clone(),
        );
        let dependency_neighbors =
            soup_realtime_outbound::task_dependency_neighbors::PropertiesTaskDependencyNeighbors(
                task_dependency_repository.clone(),
            );
        let brokers = config.kafka_brokers.as_ref().to_string();
        let entity_access_service = entity_access_service.as_ref().clone();
        let macro_event_broker = macro_event_broker.clone();
        let cancellation_token = consumer_cancellation_token.clone();
        async move {
            let mut consecutive_failures = 0_u32;
            loop {
                if cancellation_token.is_cancelled() {
                    break;
                }

                let fanout_service = SoupRealtimeServiceImpl::new(
                    EntityAccessExpander::new(entity_access_service.clone()),
                    KafkaSoupRealtimePublisher::new(macro_event_broker.clone()),
                );
                tracing::info!("starting realtime Soup entity consumer");
                let result = run_entity_update_consumer(
                    &fanout_service,
                    &brokers,
                    &soup_realtime_outbound::agent_sessions::AgentSessionPullRequestLookup(
                        session_repo.clone(),
                    ),
                    &dependency_neighbors,
                    cancellation_token.cancelled(),
                )
                .await;

                if cancellation_token.is_cancelled() {
                    break;
                }

                let restart_delay = match result {
                    Ok(()) => {
                        consecutive_failures = 0;
                        tracing::error!("realtime Soup entity consumer exited unexpectedly");
                        soup_consumer_restart_delay(1)
                    }
                    Err(error) => {
                        consecutive_failures = consecutive_failures.saturating_add(1);
                        let restart_delay = soup_consumer_restart_delay(consecutive_failures);
                        if consecutive_failures >= SOUP_CONSUMER_RESTART_ALERT_THRESHOLD {
                            tracing::error!(
                                error = ?error,
                                consecutive_failures,
                                restart_delay_secs = restart_delay.as_secs(),
                                "realtime Soup entity consumer repeatedly failed"
                            );
                        } else {
                            tracing::warn!(
                                error = ?error,
                                consecutive_failures,
                                restart_delay_secs = restart_delay.as_secs(),
                                "realtime Soup entity consumer failed; scheduling restart"
                            );
                        }
                        restart_delay
                    }
                };

                tokio::select! {
                    biased;
                    _ = cancellation_token.cancelled() => break,
                    _ = tokio::time::sleep(restart_delay) => {}
                }
            }
        }
    });

    consumer_tracker.spawn(crate::imported_channel_updates::run(
        db.clone(),
        SoupRealtimeServiceImpl::new(
            EntityAccessExpander::new(entity_access_service.as_ref().clone()),
            KafkaSoupRealtimePublisher::new(macro_event_broker.clone()),
        ),
        consumer_cancellation_token.clone(),
    ));

    let favorites_mutation_service = Arc::new(FavoritesMutationServiceImpl::new(
        favorites_service.clone(),
        entity_access_service.clone(),
    ));
    let account_manager_service = Arc::new(AccountManagerServiceImpl::new(
        PgAccountManagerRepo::new(db.clone()),
        DmAccountManagerDelivery::new(
            channels_service.clone(),
            message_commands.clone(),
            entity_access_service.clone(),
            service_urls::AppServiceUrl::new()?,
        ),
        IngressAccountManagerNotifier::new(
            notification_ingress_service.clone(),
            channels_service.clone(),
            service_urls::AppServiceUrl::new()?,
        ),
    ));
    consumer_tracker.spawn(crate::account_manager_notices::run(
        account_manager_service.clone(),
        consumer_cancellation_token.clone(),
    ));
    let user_api_key_service = Arc::new(UserApiKeyServiceImpl::new(PgUserApiKeysRepo::new(
        db.clone(),
    )));
    // The GraphQL own-calendar feed reads the primary, like the REST calendar
    // routes: a `refresh_calendar` poke goes out as the write commits, and the
    // delta it triggers would find nothing on a lagging replica, leaving the
    // change unseen until some later poke. Range reads share the pool so a
    // page cannot overwrite what a delta already applied with older rows.
    let calendar_read_service = Arc::new(calendar_events_core::service::CalendarService::new(
        calendar_events_outbound::pg::PgCalendarRepository::new(db.clone()),
    ));
    let graphql_calendar_context = graphql_calendar::CalendarGraphqlContext::new(
        calendar_read_service.clone(),
        Arc::new(calendar_events_core::changes::CalendarChangeService::new(
            calendar_events_outbound::pg::PgCalendarRepository::new(db.clone()),
        )),
    );
    // Team policy reads use the primary so a sharing downgrade cannot be
    // served from a lagging replica.
    let calendar_state = CalendarRouterState::new(
        Arc::new(
            calendar_events_core::service::CalendarService::new(
                calendar_events_outbound::pg::PgCalendarRepository::new(db.clone()),
            )
            .with_team_sharing_enabled(config.calendar_team_sharing_enabled),
        ),
        authorization_state.clone(),
    );
    // Join requests write, so they use the primary like the team policy reads.
    let calendar_join_request_state =
        calendar_events_inbound::join_request_router::CalendarJoinRequestRouterState::new(
            Arc::new(
                calendar_events_core::join_requests::CalendarJoinRequestServiceImpl::new(
                    calendar_events_outbound::pg::PgCalendarRepository::new(db.clone()),
                    calendar_events_outbound::notification_notifier::NotificationCalendarJoinRequestNotifier::new(
                        (*notification_ingress_service).clone(),
                    ),
                    calendar_events_outbound::gateway_refresh::GatewayCalendarRefresh::new(
                        (*conn_gateway_client).clone(),
                        db.clone(),
                        event_broker_tracker.clone(),
                    )
                    .with_sends(cfg!(feature = "connection_gateway")),
                ),
            ),
            authorization_state.clone(),
        );
    // Calendar writes belong to calendar_service; each GraphQL mutation then
    // answers from the primary so it reads the state its write committed.
    let graphql_calendar_mutation_context = graphql_calendar::CalendarGraphqlMutationContext::new(
        Arc::new(
            calendar_events_outbound::calendar_service_mutations::CalendarServiceMutations::new(
                service_urls::CalendarServiceUrl::new()
                    .context("calendar service url")?
                    .to_string(),
                config.internal_api_key.to_string(),
            ),
        ),
        Arc::new(calendar_events_core::changes::CalendarChangeService::new(
            calendar_events_outbound::pg::PgCalendarRepository::new(db.clone()),
        )),
    );

    // Reminder dispatch. An EventBridge rule drops a sweep tick on this queue
    // every minute; the sweep fans one message out per due firing, onto the
    // same queue, and every task in the pool delivers them in parallel.
    let reminder_dispatch_worker = {
        let queue = SqsDispatchQueue::new(
            aws_sdk_sqs::Client::new(&aws_config),
            reminder_dispatch_queue.to_string(),
        );
        let dispatch_service = ReminderDispatchService::new(
            PgRemindersRepo::new(db.clone()),
            NotificationReminderNotifier::new((*notification_ingress_service).clone()),
            queue.clone(),
        );
        DispatchWorker::new(
            reminders_core::email_followup::dispatch::EmailReminderDispatch::new(
                dispatch_service,
                email_followups.clone(),
            ),
            queue,
        )
    };

    consumer_tracker.spawn({
        let cancellation_token = consumer_cancellation_token.clone();
        async move {
            tracing::info!("starting reminder dispatch worker");
            reminder_dispatch_worker.run(cancellation_token).await;
            tracing::info!("reminder dispatch worker stopped");
        }
    });

    // Calendar event reminder dispatch: same sweep/deliver shape as reminders,
    // on its own queue. Behind a master switch — when off, the worker drains
    // the minutely tick so the queue neither backs up nor dead-letters.
    let calendar_reminder_dispatch_worker = {
        let queue = SqsCalendarDispatchQueue::new(
            aws_sdk_sqs::Client::new(&aws_config),
            calendar_reminder_dispatch_queue.to_string(),
        );
        let dispatch_service = CalendarReminderDispatchService::new(
            calendar_events_outbound::pg::PgCalendarRepository::new(db.clone()),
            NotificationCalendarReminderNotifier::new((*notification_ingress_service).clone()),
            queue.clone(),
        );
        CalendarReminderDispatchWorker::new(dispatch_service, queue)
    };

    consumer_tracker.spawn({
        let cancellation_token = consumer_cancellation_token.clone();
        let enabled = config.calendar_reminder_dispatch_enabled;
        async move {
            if enabled {
                tracing::info!("starting calendar reminder dispatch worker");
                calendar_reminder_dispatch_worker
                    .run(cancellation_token)
                    .await;
                tracing::info!("calendar reminder dispatch worker stopped");
            } else {
                tracing::info!("calendar reminder dispatch disabled; draining its queue");
                calendar_reminder_dispatch_worker
                    .drain(cancellation_token)
                    .await;
            }
        }
    });

    let api_key_search_buckets: Arc<dyn search_service_core::search_allowance::SearchTokenBuckets> =
        Arc::new(RedisRateLimitAdapter {
            redis: redis_client
                .get_connection_manager_lazy(redis::aio::ConnectionManagerConfig::new())
                .context("failed to configure the search allowance's redis connection")?,
        });
    let redis_sha_client = Arc::new(Redis::new(redis_client));

    let document_purger = Arc::new(documents_core::purge::DocumentPurger::new(
        documents_outbound::document_purge::LegacyDocumentPurgeRepository::new(
            db.clone(),
            entity_mentions.clone(),
        ),
        documents_outbound::document_purge::SqsDocumentPurgeQueue::new(sqs_client.clone()),
        documents_outbound::document_purge::RedisDocxPartReferences::new(redis_sha_client.clone()),
        macro_event_broker.clone(),
    ));

    let owned_purge_state = DssOwnedPurgeState::new(
        document_purger.clone(),
        chat_mutation_service.clone(),
        project_service.clone(),
    );

    let graphql_entity_mutation_service =
        Arc::new(service::entity_mutation::DssEntityMutationService::new(
            document_service.clone(),
            chat_mutation_service,
            channels_service.clone(),
            call_service.clone(),
            Arc::new(email_service.clone()),
            project_service.clone(),
            databases_service.clone(),
            forms_service.clone(),
            entity_access_service.clone(),
            Arc::new(outbound::entity_mutation::DssEntityLifecycleAdapter::new(
                db.clone(),
                redis_sha_client.clone(),
                sqs_client.clone(),
                macro_event_broker.clone(),
            )),
            initiative_service.clone(),
        ));

    // Routine writes still use the scheduled-action service. Read from the
    // primary pool here so the GraphQL list cannot restore stale state after
    // a REST write.
    let scheduled_action_read_service = Arc::new(ScheduledActionReadServiceImpl::new(
        Arc::new(PgScheduledActionRepo::new(
            db.clone(),
            owned_entity_registrar.clone(),
        )),
        entity_access_service.clone(),
    ));

    // Attention feeds (Home's work feed and the notifications inbox) share
    // one feed layer and these adapters: Soup candidates over the replica
    // for pages, unread counts and bulk clears, and over the primary for
    // recomputes (a change the viewer was just sent, as that change's Soup
    // patch read it) and for the rows done and seen act on, so they
    // acknowledge what a recompute showed; notification acknowledgement on
    // the primary; and live updates recomputed from the viewer's
    // notification, activity and Soup streams. Done publishes a
    // viewer-addressed Soup patch so the viewer's other sessions recompute
    // too: GraphQL notification writes publish no realtime update.
    let feed_triggers: Arc<dyn attention_feed_core::ports::FeedTriggers> = Arc::new(
        attention_feed_outbound::triggers::RealtimeFeedTriggers::new(
            websocket_notification_consumer_service.clone(),
            activity_realtime_service.clone(),
            soup_realtime_service.clone(),
        ),
    );
    let feed_viewers: Arc<dyn attention_feed_inbound::viewers::FeedViewerResolver> = Arc::new(
        attention_feed_inbound::viewers::EntityAccessFeedViewers(entity_access_service.clone()),
    );
    let graphql_work_feed_context = complete_graph::WorkFeedGraphqlContext::new(
        work_feed_core::service::WorkFeedServiceImpl::new(
            attention_feed_outbound::soup::SoupCandidateSource::new(
                soup_service.clone(),
                Arc::new(email_service.clone()),
            )
            .with_committed_reads(primary_entity_soup.clone()),
            attention_feed_outbound::notifications::ReaderFeedNotifications::new(
                graphql_notification_reader.clone(),
            ),
            attention_feed_outbound::mail::EmailFeedMail::new(Arc::new(email_service.clone())),
            attention_feed_outbound::signals::SoupRealtimeFeedSignals::new(
                KafkaSoupRealtimePublisher::new(macro_event_broker.clone()),
            ),
        ),
        feed_triggers.clone(),
        feed_viewers.clone(),
    );
    let graphql_notification_inbox_context = complete_graph::NotificationInboxGraphqlContext::new(
        notification_inbox_core::service::NotificationInboxServiceImpl::new(
            attention_feed_outbound::soup::SoupCandidateSource::new(
                soup_service.clone(),
                Arc::new(email_service.clone()),
            )
            .with_committed_reads(primary_entity_soup.clone()),
            attention_feed_outbound::notifications::ReaderFeedNotifications::new(
                graphql_notification_reader.clone(),
            ),
            attention_feed_outbound::mail::EmailFeedMail::new(Arc::new(email_service.clone())),
            attention_feed_outbound::signals::SoupRealtimeFeedSignals::new(
                KafkaSoupRealtimePublisher::new(macro_event_broker.clone()),
            ),
            // Clears are stored on the primary, with the notification state
            // they change.
            notification_outbound::bulk_action::PgBulkActions::new(db.clone()),
            notification_inbox_outbound::gateway_clear_updates::GatewayClearUpdates::new(
                conn_gateway_client.clone(),
            ),
        ),
        feed_triggers,
        feed_viewers,
        consumer_tracker.clone(),
        consumer_cancellation_token.clone(),
    );
    // Resumes clears a crashed or redeployed instance left partway.
    consumer_tracker.spawn(graphql_notification_inbox_context.clone().recover_clears());

    let sync_sessions = document_sync_router_inbound::session::SyncSessionFactory::new(
        document_sync_router_outbound::do_downstream::DoDialer::new(
            SyncServiceUrl::new()?.as_ref().parse()?,
        )?,
    );
    // GraphQL and REST share one saved-view service; each committed write
    // pushes a change to the pages that show those views.
    let saved_views = Arc::new(crate::service::saved_views::service(
        db.clone(),
        crate::outbound::saved_view_changes::ConnectionGatewaySavedViewChanges::new(
            (*conn_gateway_client).clone(),
            Arc::new(crate::service::saved_views::Membership::new(db.clone())),
            event_broker_tracker.clone(),
        ),
    ));
    // Policies name the SDK's generated kind table's members and entities.
    // A table that doesn't load leaves the service out (logged): its routes
    // answer flag-on callers 503 and DSS still starts.
    let agent_permissions_service = agent_permissions_outbound::sdk_catalog::embedded()
        .inspect_err(|error| {
            tracing::error!(error = ?error, "the SDK kind table didn't load; agent permissions are unavailable");
        })
        .ok()
        .map(|catalog| {
            Arc::new(agent_permissions_core::service::AgentPermissionsService::new(
                agent_permissions_outbound::pg::PgPolicyStore::new(db.clone()),
                catalog,
                outbound::agent_permissions_directory::BotsPermissionDirectory::new(
                    bots_service.clone(),
                    harnesses_service.clone(),
                ),
            ))
        });

    let api_context = ApiContext {
        search_term_matching,
        search_lanes: Arc::new(search_service_core::search_lanes::SearchLanes::new(
            search_service_core::search_lanes::LanePolicy::DEFAULT,
        )),
        window_indexes: Default::default(),
        api_key_search_buckets,
        search_people_names,
        saved_views,
        sync_sessions,
        dictation_state,
        graphql_work_feed_context,
        graphql_notification_inbox_context,
        contacts_ingress: contacts_ingress.clone(),
        soup_router_state: SoupRouterState::from_arc(
            soup_service.clone(),
            email_service.clone(),
            entity_access_service.clone(),
            authorization_state.clone(),
        )
        .with_favorites_reader(Arc::new(
            service::soup_favorites_reader::DssSoupFavoritesReader(favorites_service.clone()),
        )),
        favorites_state: FavoritesRouterState::new(
            favorites_service.clone(),
            entity_access_service.clone(),
            authorization_state.clone(),
        ),
        favorites_service,
        favorites_mutation_service,
        channel_labels_state: ChannelLabelsRouterState::new(
            Arc::new(ChannelLabelsServiceImpl::new(PgChannelLabelsRepo::new(
                db.clone(),
            ))),
            entity_access_service.clone(),
            authorization_state.clone(),
        ),
        channel_sections_state: ChannelLabelsRouterState::new(
            Arc::new(ChannelLabelsServiceImpl::for_sections(
                PgChannelLabelsRepo::for_sections(db.clone()),
            )),
            entity_access_service.clone(),
            authorization_state.clone(),
        ),
        time_tracking_state,
        time_report_state,
        account_manager_state: AccountManagerRouterState::new(
            account_manager_service,
            authorization_state.clone(),
            entity_access_service.clone(),
        ),
        user_api_key_state: UserApiKeyRouterState::new(
            user_api_key_service,
            authorization_state.clone(),
        ),
        slack_state,
        external_chat_state,
        reminders_state: RemindersRouterState::new(
            Arc::new(reminders_service),
            entity_access_service.clone(),
            authorization_state.clone(),
        ),
        access_requests_state: access_requests_inbound::axum_router::AccessRequestsRouterState {
            service: access_requests_service,
            authorization_state: authorization_state.clone(),
        },
        graphql_initiative_entity_loader: graphql_initiative::InitiativeEntityLoader(
            graphql_soup::soup_item_loader(
                primary_entity_soup.clone(),
                Arc::new(email_service.clone()),
                entity_access_service.as_ref().clone(),
            ),
        ),
        graphql_agent_session_entity_loader: graphql_soup::AgentSessionEntityLoader::new(
            primary_entity_soup.clone(),
            Arc::new(email_service.clone()),
            entity_access_service.as_ref().clone(),
        ),
        graphql_database_rows_context: graphql_databases::DatabaseRowsGraphqlContext::new(
            database_sql_runner_core::view_rows::DatabaseViewRows::new(
                databases_service.clone(),
                databases_outbound::pg_view_rows::PgViewRows::new(db.clone()),
            ),
            entity_access_service.clone(),
            graphql_soup::soup_item_loader(
                primary_entity_soup.clone(),
                Arc::new(email_service.clone()),
                entity_access_service.as_ref().clone(),
            ),
        ),
        graphql_database_row_search_context:
            graphql_databases::DatabaseRowSearchGraphqlContext::new(databases_service.clone()),
        graphql_database_references_context:
            graphql_databases::DatabaseReferencesGraphqlContext::new(databases_service.clone()),
        graphql_primary_channel_soup: graphql_soup::PrimaryChannelSoup(primary_channel_soup),
        graphql_sync_stream_soup: graphql_soup::SyncStreamSoup(sync_stream_soup),
        graphql_primary_soup_item_loader: graphql_soup::PrimarySoupItemLoader::new(
            primary_entity_soup,
            Arc::new(email_service.clone()),
            entity_access_service.as_ref().clone(),
        ),
        // Ordinary single-entity GraphQL reads use the replica-backed Soup
        // and email readers. Subscription hydration, `soupEntity`, and
        // mutation replies above read the primary.
        graphql_soup_item_loader: graphql_soup::soup_item_loader_with_team_access(
            soup_service.clone(),
            Arc::new(readonly_email_service),
            entity_access_service.as_ref().clone(),
        ),
        email_focus_reader: Arc::new(email_core::focus::FocusQueries::new(
            email_outbound::FocusPgRepository(readonly_db.clone()),
        )),
        graphql_crm_context: graphql_crm::CrmGraphqlContext::new(pipeline_service.clone()),
        graphql_crm_mutation_context: graphql_crm::CrmMutationContext::new(
            Arc::new(crm_service.clone()),
            entity_access_service.clone(),
        )
        .with_merge_service(merge_service.clone(), entity_access_service.clone())
        .with_removal_service(removal_service.clone(), entity_access_service.clone())
        .with_pipeline_service(pipeline_service.clone(), entity_access_service.clone()),
        graphql_initiative_context: graphql_initiative::InitiativeGraphqlContext::new(
            initiative_service.clone(),
            entity_access_service.clone(),
        ),
        // The vault's metadata reads the primary through its own services.
        graphql_password_vault_hints: graphql_passwords::PasswordVaultHints(
            password_vault_realtime,
        ),
        graphql_passwords_context: graphql_passwords::PasswordsGraphqlContext {
            vault: passwords_state.service.clone(),
            agents: passwords_agent_state.service.clone(),
        },
        // Time tracking reads the primary: an entry list is read right after
        // the write that changed it.
        graphql_time_tracking_context: graphql_time_tracking::TimeTrackingGraphqlContext::new(
            time_tracking_service,
            entity_access_service.clone(),
        ),
        graphql_time_report_context: graphql_time_tracking::TimeReportGraphqlContext::new(
            time_report_service,
            entity_access_service.clone(),
        ),
        graphql_team_agent_mail_context:
            graphql_team_agent_mail::TeamAgentMailGraphqlContext::new(
                Arc::new(team_agents_core::oversight::AgentOversight::new(
                    team_agents_outbound::pg_team_agents_repo::PgTeamAgentsRepo::new(db.clone()),
                    Some(flags.clone()),
                    team_agents_outbound::email_service_mail::EmailServiceMailReader::new(
                        email_rpc_client,
                    ),
                    team_agents_outbound::billing_model_costs::BillingAgentModelCosts(
                        ai_billing_outbound::PgUsageReader::new(db.clone()),
                    ),
                )),
                entity_access_service.clone(),
            ),
        graphql_team_agent_mail_hints: graphql_team_agent_mail::TeamAgentMailHints(
            agent_mail_realtime,
        ),
        graphql_scheduled_action_context: ScheduledActionGraphqlContext::new(
            scheduled_action_read_service,
        ),
        graphql_contacts_context,
        graphql_calendar_context,
        graphql_calendar_mutation_context,
        initiative_service: initiative_service.clone(),
        project_template_applications: Arc::new(project_templates_outbound::application::PgProjectApplications::new(db.clone())),
        whole_day_dates: properties_outbound::whole_day_dates::whole_day_dates(
            Some(flags.clone()),
            flag_refresh,
        ),
        initiative_state: InitiativeRouterState::new(
            initiative_service,
            entity_access_service.clone(),
            authorization_state.clone(),
        ),
        initiative_activity_state:
            project_inbound::axum_router::InitiativeActivityRouterState::new(
                Arc::new(project_core::history::InitiativeHistory::new(
                    activity_outbound::pg_activity_repo::PgActivityRepo::new(readonly_db.clone()),
                    entity_access_service.clone(),
                    properties_service.clone(),
                )),
                entity_access_service.clone(),
                authorization_state.clone(),
            ),
        sql_state: database_sql_runner_inbound::axum_router::SqlRouterState::new(
            sql_service,
            authorization_state.clone(),
        ),
        databases_state: databases_inbound::axum_router::DatabasesRouterState::new(
            databases_service,
            entity_access_service.clone(),
            authorization_state.clone(),
        ),
        database_webhooks_state:
            database_webhooks_inbound::axum_router::DatabaseWebhooksRouterState::new(
                database_webhooks_service,
                entity_access_service.clone(),
                authorization_state.clone(),
            ),
        forms_state: forms_inbound::axum_router::FormsRouterState::new(
            forms_service,
            entity_access_service.clone(),
            authorization_state.clone(),
        ),
        artifacts_state,
        office_runtime,
        office_runtime_state,
        database_starter_state: databases_inbound::starter_router::DatabaseStarterRouterState::new(
            Arc::new(databases_core::starter::DatabaseStarterServiceImpl::new(
                databases_outbound::pg_starter::PgDatabaseStarterRepo::new(
                    db.clone(),
                    properties_outbound::properties_pg_repo::PropertiesPgRepo::new(db.clone()),
                ),
                macro_event_broker.clone(),
            )),
            authorization_state.clone(),
        ),
        collab_surface_state: CollabSurfaceRouterState::new(
            collab_surface_service,
            entity_access_service.clone(),
            authorization_state.clone(),
        ),
        graphql_soup_schema: complete_graph::build_schema_from_arcs(
            soup_service,
            soup_realtime_service,
            websocket_notification_consumer_service,
            activity_realtime_service.clone(),
        ),
        agent_session_log_subscriptions: complete_graph::agent_session_log_subscriptions(
            agent_session_log_realtime,
        ),
        agent_session_activity_subscriptions: complete_graph::agent_session_activity_subscriptions(
            activity_realtime_service,
            db.clone(),
        ),
        ai_usage_subscriptions: graphql_ai_usage::ai_usage_subscriptions(ai_usage_realtime),
        graphql_notification_reader,
        graphql_notification_writer,
        graphql_active_notification_ids_context:
            complete_graph::ActiveNotificationIdsGraphqlContext::new(
                notification_core::active_notification_ids::ActiveNotificationIdService::new(
                    notification_outbound::active_notification_ids::PgActiveNotificationIdRepository(
                        readonly_db.clone(),
                    ),
                    model_notifications::NotifEvent::EVENT_TYPES,
                ),
            ),
        // GraphQL reads the activity log through the readonly pool; the
        // Kafka consumer's writer-pool repo above is separate on purpose.
        activity_reader: complete_graph::ActivityPortReader::new(Arc::new(
            activity_core::visible_reads::VisibleActivityReads::new(
                activity_outbound::pg_activity_repo::PgActivityRepo::new(readonly_db.clone()),
                crate::service::activity::EntityAccessActivityAudience::new(
                    entity_access_service.clone(),
                ),
                properties_service.clone(),
            ),
        )),
        graphql_entity_mutation_service,
        github_sync_service: Arc::new(github_sync_service_impl),
        github_pull_request_index_state,
        github_pull_request_state,
        github_pull_request_changes_state,
        github_pull_request_images_state,
        foreign_entity_state,
        db: db.clone(),
        readonly_db: readonly_pool::ReadOnlyPool(readonly_db.clone()),
        redis_client: redis_sha_client,
        s3_client: s3,
        dynamodb_client: Arc::new(dynamodb_client),
        dynamo_db,
        macro_event_broker: macro_event_broker.clone(),
        sqs_client: sqs_client.clone(),
        document_purger,
        notification_ingress_service: notification_ingress_service.clone(),
        conn_gateway_client: conn_gateway_client.clone(),
        sync_service_client: sync_service_client.clone(),
        system_properties_service: system_properties_service.clone(),
        properties_service: properties_service.clone(),
        entity_property_hydrator,
        task_settings_state: properties_inbound::task_settings::TaskSettingsRouterState {
            service: Arc::new(properties_core::task_settings::TaskSettingsService::new(
                properties_outbound::task_settings::PgTaskSettingsRepository::new(db.clone()),
            )),
            authorization: authorization_state.clone(),
        },
        status_options_state: properties_inbound::status_options::StatusOptionsRouterState {
            service: Arc::new(properties_core::status_options::StatusOptionsService::new(
                properties_outbound::status_options::PgStatusOptionsRepository::new(db.clone()),
                flags.clone(),
            )),
            authorization: authorization_state.clone(),
        },
        task_dependency_repository,
        opensearch_client: Arc::new(opensearch_client),
        passwords_state,
        passwords_agent_state,
        agent_approvals_state,
        authorization_state: authorization_state.clone(),
        jwt_validation_args,
        dss_auth_key,
        // Shared frecency storage and legacy channel list routes.
        frecency_storage,
        channel_list_state,
        entity_access_service: entity_access_service.clone(),
        calendar_state,
        calendar_join_request_state,
        projects_state: ProjectRouterState {
            service: project_service,
            access_service: entity_access_service.clone(),
            authorization_state: authorization_state.clone(),
            non_user_owners,
        },
        documents_state: DocumentRouterState {
            service: document_service,
            access_service: entity_access_service.clone(),
            authorization_state: authorization_state.clone(),
            pool: db.clone(),
            task_dedup_service,
            lexical_client: lexical_client.clone(),
            creator: document_creator,
            ai_editing: document_ai_editing,
            editing_worker,
            messages: message_service.clone(),
            canvas: canvas_routes,
            spreadsheet: document_spreadsheet,
            spreadsheet_ai_edit: document_spreadsheet_ai_edit,
            presentations: Arc::new(
                documents_core::presentation::PresentationService::new(
                    document_files.clone(),
                    office_presentation_adapter,
                )
                .with_images(rendered_images),
            ),
            word_documents,
            designs: Arc::new(documents_core::design::DesignService::new(
                document_files.clone(),
            )),
            photoshop_documents: Arc::new(documents_core::photoshop::PhotoshopService::new(
                document_files.clone(),
            )),
            illustrator_documents: Arc::new(
                documents_core::illustrator::IllustratorService::new(document_files),
            ),
            document_permission_jwt_secret: config.document_permission_jwt.as_ref().to_string(),
            non_user_owners,
            adapters: documents_outbound::adapters::ClientDocumentAdapters::new(
                lexical_client.clone(),
                sync_service_client.clone(),
            ),
        },
        config: Arc::new(config),
        channel_service: channels_service.clone(),
        channels_state: ChannelsRouterState::from_arc(
            channels_service,
            (*entity_access_service).clone(),
            authorization_state.clone(),
        ),
        messages_state,
        guest_chat_service,
        annotation_service,
        bots_state: bots_inbound::axum_router::BotsRouterState::new(
            bots_service.clone(),
            (*entity_access_service).clone(),
            authorization_state.clone(),
        ),
        harnesses_state: harnesses_inbound::axum_router::HarnessesRouterState::new(
            harnesses_service,
            authorization_state.clone(),
        ),
        agent_permissions_state:
            agent_permissions_inbound::axum_router::AgentPermissionsRouterState::new(
                agent_permissions_service,
                authorization_state.clone(),
                Arc::new(agent_permissions_outbound::flag::PermissionsFlag::new(Some(
                    agent_permissions_flags,
                ))),
            ),
        channel_bot_webhook_state,
        call_state,
        call_webhook_state,
        call_public_rate_limiter,
        sync_stream_budget,
        sync_stream_switch,
        webhook_state,
        mcp_subscription_state,
        call_internal_state,
        cal_webhook_state,
        entity_access_management_service,
        pipeline_state: crm_inbound::pipelines::PipelineRouterState {
            service: pipeline_service,
            access: entity_access_service.clone(),
            authorization: authorization_state.clone(),
        },
        merge_state: crm_inbound::record_merge::MergeRouterState {
            merges: merge_service,
            entity_access: entity_access_service.clone(),
            authorization: authorization_state.clone(),
        },
        removal_state: crm_inbound::mailbox_removal::RemovalRouterState {
            removals: removal_service,
            entity_access: entity_access_service.clone(),
            authorization: authorization_state.clone(),
        },
        pipeline_workflow_state: crm_inbound::pipeline_workflows::PipelineWorkflowRouterState {
            workflows: pipeline_workflows,
            transfer: crm_transfer,
            authorization: authorization_state.clone(),
        },
        crm_state: crm_inbound::axum_router::CrmRouterState {
            service: Arc::new(crm_service),
            stage_service: Arc::new(crm_core::stages::CrmStageServiceImpl::new(
                crm_outbound::companies_repo::CompaniesRepositoryImpl::new(db.clone()),
            )),
            entity_access_service: entity_access_service.clone(),
            authorization_state: authorization_state.clone(),
        },
        owned_purge_state,
    };

    #[cfg(feature = "delete_document_worker")]
    {
        let editing_worker_client = Arc::new(
            documents_outbound::editing_worker_client::ReqwestEditingWorkerClient::from_url(
                AiEditingWorkerUrl::new()?.to_string(),
            )
            .with_internal_auth_key(Some(api_context.config.internal_api_key.to_string())),
        );

        // Spawn the delete document worker.
        let delete_worker_ctx = service::delete_document_worker::DeleteDocumentWorkerContext {
            worker: Arc::new(delete_document_worker),
            db: db.clone(),
            s3_client: api_context.s3_client.clone(),
            redis_client: api_context.redis_client.clone(),
            sync_service_client: api_context.sync_service_client.clone(),
            editing_worker_client,
            properties_service: api_context.properties_service.clone(),
        };

        tokio::spawn(async move {
            service::delete_document_worker::run_worker(delete_worker_ctx).await;
        });
    }

    late_bound_search.bind(crate::rpc::search::DssSearch::from_api_context(
        &api_context,
    ));

    let rpc_stop = tokio_util::sync::CancellationToken::new();
    let rpc_drain = crate::rpc::serve(
        api_context.clone(),
        &internal_rpc_credentials,
        rpc_stop.clone(),
    )
    .await?;
    let server_result = api::setup_and_serve(api_context, rpc_stop).await;

    // `rpc_stop` fired at SIGTERM alongside HTTP and `sync_sessions`, so the
    // gRPC listener has already been draining in parallel. Finish waiting for
    // in-flight RPCs concurrently with the post-HTTP drains before flushing
    // `event_broker_tracker`, keeping total shutdown inside ECS's 40s budget.
    tokio::join!(
        rpc_drain,
        async {
            // Stops and resumes of call recordings answered before the shutdown
            // finish their media steps on their own tasks.
            tracing::info!("finishing call recording changes");
            call_service.finish_recording_changes().await;
        },
        async {
            tracing::info!("stopping event consumers");
            consumer_cancellation_token.cancel();
            consumer_tracker.close();
            consumer_tracker.wait().await;
            tracing::info!("event consumers stopped");
        },
        async {
            // Running imports stop at their next checkpoint and hand their runs over.
            import_jobs.hand_over().await;
        },
    );

    tracing::info!("waiting for event broker publishes to drain");
    event_broker_tracker.close();
    match tokio::time::timeout(EVENT_BROKER_DRAIN_TIMEOUT, event_broker_tracker.wait()).await {
        Ok(()) => tracing::info!("event broker publishes drained"),
        Err(error) => {
            tracing::warn!(
                error=?error,
                timeout_seconds = EVENT_BROKER_DRAIN_TIMEOUT.as_secs(),
                "timed out waiting for event broker publishes to drain"
            );
        }
    }

    server_result
}

/// Matches `INTERNAL_RPC_STOP_TIMEOUT_SECONDS` in
/// `infra/packages/resources/src/resources/internal_rpc_load_balancer.ts`.
const ECS_STOP_TIMEOUT: Duration = Duration::from_secs(40);
const EVENT_BROKER_DRAIN_TIMEOUT: Duration = Duration::from_secs(10);

// Worst-case RPC drain (20s, overlapping HTTP/sync_sessions and post-HTTP
// drains) plus the final event-broker flush (10s) leaves 10s of headroom
// inside ECS's 40s stopTimeout.
const _: () = assert!(
    crate::rpc::DRAIN_TIMEOUT.as_secs() + EVENT_BROKER_DRAIN_TIMEOUT.as_secs()
        < ECS_STOP_TIMEOUT.as_secs()
);
