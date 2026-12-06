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
use account_manager::{
    domain::service::AccountManagerServiceImpl,
    inbound::axum_router::AccountManagerRouterState,
    outbound::{
        dm_delivery::DmAccountManagerDelivery, pg_account_manager_repo::PgAccountManagerRepo,
    },
};
use agent_session_realtime::{
    domain::service::AgentSessionLogConsumerService,
    outbound::redis_stream::consumer::RedisLogStreamConsumer,
};
use analytics_client::{AnalyticsClient, AnalyticsClientConfig, MetaConfig};
use anyhow::Context;
use bots::{domain::service::BotServiceImpl, outbound::pg_bots_repo::PgBotsRepo};
use cal::{
    domain::service::{CalConfig, CalEventMeta, CalWebhookServiceImpl},
    inbound::cal_webhook_router::CalWebhookRouterState,
    outbound::analytics_client::AnalyticsClientSink,
};
use calendar_events::domain::reminder_dispatch::CalendarReminderDispatchService;
use calendar_events::inbound::axum_router::CalendarRouterState;
use calendar_events::inbound::dispatch_worker::CalendarReminderDispatchWorker;
use calendar_events::outbound::notification_notifier::NotificationCalendarReminderNotifier;
use calendar_events::outbound::sqs_dispatch_queue::SqsCalendarDispatchQueue;
use call::{
    domain::service::CallServiceImpl,
    inbound::axum_router::{CallRouterState, InternalCallRouterState, WebhookRouterState},
    outbound::{
        ai_call_summarizer::AiCallSummarizer,
        livekit_rtc_client::LivekitRtcClient,
        pg_call_repo::PgCallRepo,
        pg_voice_repo::PgVoiceRepo,
        s3_recording_storage::{RecordingCloudFrontConfig, S3RecordingStorage},
    },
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
use collab_surface::inbound::axum_router::CollabSurfaceRouterState;
use connection::{
    domain::service::ConnectionServiceImpl,
    outbound::connection_gateway_client::ConnectionGatewayImpl,
};
use connection_gateway_client::client::ConnectionGatewayClient;
use documents_hex::domain::models::CloudFrontConfig;
use documents_hex::domain::service::DocumentServiceImpl;
use documents_hex::inbound::axum_router::DocumentRouterState;
use documents_hex::outbound::pg_document_repo::PgDocumentRepo;
use documents_hex::outbound::s3_upload_url::S3UploadUrlAdapter;
use dynamodb_client::DynamodbClient;
use email::{
    domain::{ports::ReadonlyEmailPreviewAdapter, service::EmailServiceImpl},
    outbound::EmailPgRepo,
};
use embedding::embedding_provider::openai::TextEmbedding3Small;
use entity_registry::OwnerGrantPolicy;
use entity_registry_db_utils::OwnedEntityRegistrar;
use favorites::{
    domain::{mutation_service::FavoritesMutationServiceImpl, service::FavoritesServiceImpl},
    inbound::axum_router::FavoritesRouterState,
    outbound::pg_favorites_repo::PgFavoritesRepo,
};
use foreign_entity::{
    domain::service::ForeignEntityServiceImpl, inbound::axum_router::ForeignEntityRouterState,
    outbound::pg_foreign_entity_repo::PgForeignEntityRepo,
};
use frecency::{domain::services::FrecencyQueryServiceImpl, outbound::postgres::FrecencyPgStorage};
use github::domain::service::{
    GithubSyncConfig, GithubSyncServiceImpl, InstallationTokenConfig, InstallationTokenService,
    PullRequestIndexService,
};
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
use graphql_scheduled_action::ScheduledActionGraphqlContext;
use harnesses::outbound::pg_harness_repo::PgHarnessRepo;
use initiative::{
    domain::service::InitiativeServiceImpl, inbound::axum_router::InitiativeRouterState,
    outbound::PgInitiativeRepo,
};
use lexical_client::LexicalClient;
use macro_auth::middleware::decode_jwt::JwtValidationArgs;
use macro_authorization::{
    InternalAuthConfig, MacroAuthJwtValidator, MacroAuthorizationServiceImpl,
    MacroAuthorizationState, PgBotAuthorizationRepo, PgBotAuthorizer, PgHarnessAuthorizationRepo,
    PgHarnessAuthorizer, PgUserApiKeyAuthorizationRepo, PgUserApiKeyAuthorizer,
};
use macro_env_var::maybe_env_vars;
use macro_event_broker::{KafkaEventPublisher, MacroEventBrokerService};
use macro_service_urls::{
    AiEditingWorkerUrl, ConnectionGatewayUrl, LexicalServiceUrl, StaticFileServiceUrl,
    SyncServiceUrl,
};
use macro_sha_count_client::Redis;
use messages::domain::timeline_updates::{ChannelTimelineFanout, ChannelTimelineFanoutError};
use notification::domain::service::{
    NotificationReaderService, PlatformArnConfig, SqsNotificationIngress,
    WebSocketNotificationConsumerService,
};
use notification::outbound::{notification_consumer::NotificationTopicConsumer, queue::SqsQueue};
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
};
use rate_limit::{RateLimitServiceImpl, RedisRateLimitAdapter};
use reminders::{
    domain::service::dispatch::ReminderDispatchService,
    inbound::{axum_router::RemindersRouterState, dispatch_worker::DispatchWorker},
    outbound::{
        notification_notifier::NotificationReminderNotifier, pg_reminders_repo::PgRemindersRepo,
        sqs_dispatch_queue::SqsDispatchQueue,
    },
};
use scheduled_action::domain::read_service::ScheduledActionReadServiceImpl;
use scheduled_action::outbound::pg_scheduled_action_repo::PgScheduledActionRepo;
use secretsmanager_client::SecretManager;
use soup::{
    domain::service::SoupImpl, inbound::axum_router::SoupRouterState,
    outbound::pg_soup_repo::PgSoupRepo,
};
use soup_realtime::{
    domain::service::{SoupRealtimeConsumerService, SoupRealtimeServiceImpl},
    outbound::{
        entity_access::EntityAccessExpander, kafka_publisher::KafkaSoupRealtimePublisher,
        soup_consumer::SoupTopicConsumer,
    },
};
use sqlx::{PgPool, postgres::PgPoolOptions};
use std::{sync::Arc, time::Duration};
use sync_service_client::SyncServiceClient;
use system_properties::{PgSystemPropertiesRepository, SystemPropertiesServiceImpl};
use task_dedup::{
    TaskDedupService,
    outbound::{
        cohere::CohereReranker,
        connection_gateway::ConnectionGatewayTaskDedupNotifier,
        judge::AgentDuplicateJudge,
        postgres::{PgTaskMatchRepo, PgTaskVectorDb},
    },
};
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use user_api_key::{
    domain::service::UserApiKeyServiceImpl, inbound::axum_router::UserApiKeyRouterState,
    outbound::pg_user_api_keys_repo::PgUserApiKeysRepo,
};

const SOUP_CONSUMER_RESTART_MAX_DELAY_SECS: u64 = 60;
const SOUP_CONSUMER_RESTART_ALERT_THRESHOLD: u32 = 5;

const DEFAULT_POSTHOG_HOST: &str = "https://us.i.posthog.com";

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
    let webhook_event_queue = webhook::outbound::SqsWebhookQueue::new(
        Arc::new(sqs_client.clone()),
        macro_queues::WebhookEventQueue::new().to_string(),
        config.webhook_queue_max_messages,
        config.webhook_queue_wait_time_seconds,
    );

    let contacts_ingress = Arc::new(contacts::domain::service::SqsContactsIngress {
        queue: contacts::outbound::ingress::SqsContactsQueue::new(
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
    let import_jobs = ai_tools::ImportJobs::new();
    let macro_event_broker = MacroEventBrokerService::new(
        KafkaEventPublisher::new(config.kafka_brokers.as_ref())
            .context("failed to create kafka event publisher")?,
        event_broker_tracker.clone(),
    );
    let bots_repo = PgBotsRepo::new(db.clone());
    // This process's one connectors composition: the agent API and the
    // Macro agent's tools read connections only through it. `None` where the
    // MCP credentials key is not configured.
    let connectors = match ai_tools::connectors_config::connectors_config_from_env(env).await? {
        Some(connectors_config) => Some(
            connectors::composition::compose(
                connectors_config,
                db.clone(),
                Arc::new(redis_client.clone()),
                authentication_service_client::AuthServiceClient::new(
                    config
                        .authentication_service_secret_key
                        .as_ref()
                        .to_string(),
                    macro_service_urls::AuthServiceUrl::new()?.to_string(),
                ),
            )
            .map_err(|report| anyhow::anyhow!("failed to compose connectors: {report:?}"))?,
        ),
        None => None,
    };
    // The agent API checks a newly selected MCP app against the connectors
    // catalog, the same check the ConfigureAgent tool makes.
    let bots_service = BotServiceImpl::new(
        bots_repo,
        macro_event_broker.clone(),
        harnesses::domain::service::HarnessServiceImpl::new(
            PgHarnessRepo::new(db.clone()),
            hosted_runtimes::outbound::pg::PgComputerAgents::new(db.clone()),
        ),
    )
    .with_mcp_apps(ai_tools::ConnectorsAppCatalog::new(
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
    let harnesses_service = harnesses::domain::service::HarnessServiceImpl::new(
        PgHarnessRepo::new(db.clone()),
        hosted_runtimes::outbound::pg::PgComputerAgents::new(db.clone()),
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
    let flags = feature_flags::outbound::posthog::PostHogFeatureFlags::new(
        config.posthog_host.value().unwrap_or(DEFAULT_POSTHOG_HOST),
        config.posthog_api_key.as_ref().to_owned(),
        // Availability checks on interactive paths must fail closed promptly.
        Duration::from_millis(300),
        config.environment,
    )
    .map_err(|error| anyhow::anyhow!("invalid feature flag configuration: {error}"))?;
    let sync_stream_switch = Arc::new(
        crate::api::graphql_soup::stream::switch::SyncStreamSwitch::new(
            config.environment,
            flags.clone(),
        ),
    );
    let mailbox_action_chunks =
        email::domain::models::mailbox_action::MailboxActionChunking::default();
    consumer_tracker.spawn(feature_flags::polling::run(
        Some(flags.clone()),
        feature_flags::polling::DefaultOffFlag {
            key: email::domain::models::mailbox_action::MAILBOX_ACTION_CHUNKS_FLAG,
            name: "mailbox action chunks",
            context: feature_flags::ServiceContext::new(
                email::domain::models::mailbox_action::MAILBOX_ACTION_FLAGS_CONTEXT,
            ),
            set: {
                let switch = mailbox_action_chunks.clone();
                move |enabled| switch.set(enabled)
            },
        },
        consumer_cancellation_token.clone().cancelled_owned(),
    ));
    // DSS only reads CRM rows — no-op resolver keeps reqwest/scraper
    // out of this binary.
    let crm_service = crm::domain::service::CrmServiceImpl::new(
        crm::outbound::companies_repo::CompaniesRepositoryImpl::new(db.clone()),
        crm::outbound::no_op_resolver::NoOpCompanyMetadataResolver,
    )
    .with_thread_exclusion_gate(Arc::new(
        crm::outbound::thread_exclusions::FlaggedThreadExclusions(flags.clone()),
    ))
    .with_selective_email_gate(Arc::new(
        crm::outbound::email_policy::FlaggedSelectiveEmail(flags.clone()),
    ));
    let entity_access_service = Arc::new(
        entity_access::domain::service::EntityAccessServiceImpl::new(
            entity_access::outbound::PgAccessRepository::new(db.clone()),
        ),
    );

    // Gmail send-as lookups for the composer and the Macro agent's email tools.
    let send_as_auth_client = Arc::new(authentication_service_client::AuthServiceClient::new(
        config
            .authentication_service_secret_key
            .as_ref()
            .to_string(),
        macro_service_urls::AuthServiceUrl::new()?.to_string(),
    ));
    let email_service = EmailServiceImpl::new(
        EmailPgRepo::new(db.clone())
            .with_rule_discovery(Arc::new(
                crm::outbound::email_rule_discovery::PgEmailRuleDiscovery,
            ))
            .with_action_chunking(mailbox_action_chunks),
        frecency_service.clone(),
        sqs_client.clone(),
        crm_service.clone(),
        entity_access_management::domain::service::EntityAccessManagementServiceImpl::new(
            entity_access_management::outbound::PgRepository::new(db.clone()),
        ),
        config.sent_undo_delay_secs,
    )
    .with_sender_provider(email::outbound::GmailSenderProvider::new(
        gmail_client::GmailClient::without_watch(),
        email::outbound::GmailTokenProviderImpl::lazy(
            redis_client.clone(),
            send_as_auth_client.clone(),
        ),
    ))
    .with_shared_thread_replies(email::outbound::EntityAccessSharedThreadReplies::new(
        db.clone(),
        (*entity_access_service).clone(),
    ))
    .with_macro_event_broker(macro_event_broker.clone());
    let readonly_email_service = ReadonlyEmailPreviewAdapter(
        EmailServiceImpl::new(
            EmailPgRepo::new(readonly_db.clone()).with_rule_discovery(Arc::new(
                crm::outbound::email_rule_discovery::PgEmailRuleDiscovery,
            )),
            frecency_service.clone(),
            sqs_client.clone(),
            crm_service.clone(),
            entity_access_management::domain::service::EntityAccessManagementServiceImpl::new(
                entity_access_management::outbound::PgRepository::new(readonly_db.clone()),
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
    let graphql_notification_reader: Arc<ai_tools::ToolNotificationService> =
        Arc::new(NotificationReaderService {
            repository: notification::outbound::repository::DbNotificationRepository::new(
                db.clone(),
            ),
            queue: ai_tools::ToolNotificationQueue::Sqs(ingress_queue.clone()),
            sns_endpoint: ai_tools::NoOpSnsEndpointManager,
            platform_config: PlatformArnConfig {
                apns_platform_arn: String::new(),
                fcm_platform_arn: String::new(),
                apns_voip_platform_arn: String::new(),
            },
            realtime: notification::domain::ports::NoopNotificationRealtimePublisher,
        });
    // State changes made through GraphQL are published, so every session of
    // the viewer's hears them.
    let graphql_notification_writer: Arc<crate::api::context::GraphqlNotificationWriter> =
        Arc::new(NotificationReaderService {
            repository: notification::outbound::repository::DbNotificationRepository::new(
                db.clone(),
            ),
            queue: ai_tools::ToolNotificationQueue::Sqs(ingress_queue.clone()),
            sns_endpoint: ai_tools::NoOpSnsEndpointManager,
            platform_config: PlatformArnConfig {
                apns_platform_arn: String::new(),
                fcm_platform_arn: String::new(),
                apns_voip_platform_arn: String::new(),
            },
            realtime: notification::outbound::kafka_notification_realtime::KafkaNotificationRealtimePublisher::new(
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
        .with_initiative_assignees(Arc::new(
            initiative::domain::assignees::InitiativeAssignees::new(PgInitiativeRepo::new(
                db.clone(),
            )),
        )),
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
        documents_hex::outbound::markdown_init::LexicalSyncMarkdownInitializer::detached(
            lexical_client.as_ref().clone(),
            sync_service_client.as_ref().clone(),
        );

    let connection_gateway = Arc::new(ConnectionGatewayImpl::new(conn_gateway_client.clone()));

    let access_requests_repo =
        Arc::new(access_requests::outbound::postgres::PgRequestRepository::new(db.clone()));
    let access_requests_service =
        Arc::new(access_requests::domain::service::AccessRequestService::new(
            access_requests_repo.clone(),
            entity_access_service.clone(),
            access_requests::domain::ports::SystemClock,
        ));
    consumer_tracker.spawn(access_requests::inbound::dispatch::run(
        access_requests_repo,
        crate::outbound::access_requests::AccessRequestDelivery {
            withdrawal: Arc::new(
                notification::outbound::withdrawal::PgNotificationWithdrawal(db.clone()),
            ),
            ingress: notification_ingress_service.clone(),
            reader: graphql_notification_reader.clone(),
            connection: connection_gateway.clone(),
        },
        consumer_cancellation_token.clone(),
    ));

    let connection_service =
        ConnectionServiceImpl::new(entity_access_service.clone(), connection_gateway.clone());

    let entity_access_management_service =
        entity_access_management::domain::service::EntityAccessManagementServiceImpl::new(
            entity_access_management::outbound::PgRepository::new(db.clone()),
        );

    let chat_mutation_service = Arc::new(
        chat::domain::service::ChatServiceImpl::new_without_tools(
            chat::outbound::postgres::PgChatRepo::new(db.clone(), owned_entity_registrar.clone()),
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

    let docx_live = crate::outbound::docx_export::DocxLiveExports::new(flags.clone());
    let document_service = Arc::new(
        DocumentServiceImpl::new(
            document_repo,
            cloudfront_config,
            sync_service_client.as_ref().clone(),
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
        // Word documents' copies and text come from their rooms where the
        // rollout flag is on.
        .with_docx_live(docx_live.flag.clone()),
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
                github_pull_requests::broker::BrokerGithubPullRequestPublisher(
                    macro_event_broker.clone(),
                ),
            ),
        ),
        (*notification_ingress_service).clone(),
        PgGithubSyncRepo::new(db.clone()),
        GithubSyncClientImpl::default(),
        ConnectionGatewayGithubRealtime::new(conn_gateway_client.clone()),
    )
    .with_webhook_publisher(github::broker::BrokerGithubWebhookPublisher(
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
    let call_repo = PgCallRepo::new(db.clone());
    let egress_config = match (
        config::CallRecordingS3Bucket::new(),
        config::CallRecordingS3Region::new(),
        config::CallRecordingS3AccessKey::new(),
        config::CallRecordingS3Secret::new(),
    ) {
        (Some(bucket), Some(region), Some(access_key), Some(secret)) => {
            tracing::info!(bucket = bucket.as_ref(), "call recording enabled");
            Some(call::domain::models::EgressS3Config {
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
        ai_usage::pg_recorder_with_enforcement(db.clone(), config.enable_ai_usage_enforcement),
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
                notification::outbound::repository::DbNotificationRepository::new(db.clone());
            let voip_mobile = notification::outbound::mobile::MobilePushAdapter {
                push_service: aws_sdk_sns::Client::new(&aws_config),
                apns_bundle_id: bundle_id.to_string(),
                voip_bundle_id: Some(format!("{}.voip", bundle_id.as_ref())),
            };
            tracing::info!(
                bundle_id = bundle_id.as_ref(),
                voip_arn = voip_arn.as_ref(),
                "voip push enabled"
            );
            Some(notification::domain::service::VoipPushServiceImpl::new(
                voip_repo,
                voip_mobile,
            ))
        }
    } else {
        tracing::info!("voip push disabled: APPLE_BUNDLE_ID or SNS_APNS_VOIP_PLATFORM_ARN not set");
        None
    };
    let call_service_builder = call_service_builder.with_voip_push_sender(voip_sender);

    let call_root_poster = call::outbound::channel_threads::LateCallRootPoster::default();
    let call_service_builder = call_service_builder
        .with_voice_repo(PgVoiceRepo::new(db.clone()))
        .with_event_broker(macro_event_broker.clone());

    // The provisioner signs with the Passwords key and issuer too. Until a
    // vault's `macro-provisioner` mount is bootstrapped, its logins are denied
    // and setups stay `setting_up` for the resume worker to retry.
    let (passwords_provider, passwords_setup): (
        Arc<dyn passwords::domain::ports::SecretProvider>,
        Arc<dyn passwords::domain::ports::VaultSetup>,
    ) = match (
        config.openbao_address.value(),
        config.passwords_jwt_issuer.value(),
        config.passwords_jwt_signing_key.value(),
    ) {
        (None, None, None) => (
            Arc::new(passwords::outbound::openbao::UnavailableProvider),
            Arc::new(passwords::outbound::vault_setup::NoVaultSetup),
        ),
        (Some(address), Some(issuer), Some(signing_key)) => (
            Arc::new(
                passwords::outbound::openbao::OpenBaoProvider::new(
                    address.to_owned(),
                    issuer.to_owned(),
                    signing_key,
                )
                .map_err(|_| anyhow::anyhow!("invalid Passwords OpenBao configuration"))?,
            ),
            Arc::new(
                passwords::outbound::vault_setup::OpenBaoVaultSetup::new(
                    address.to_owned(),
                    issuer.to_owned(),
                    signing_key,
                )
                .map_err(|_| anyhow::anyhow!("invalid Passwords OpenBao configuration"))?,
            ),
        ),
        _ => anyhow::bail!(
            "Passwords requires OPENBAO_ADDRESS, PASSWORDS_JWT_ISSUER and PASSWORDS_JWT_SIGNING_KEY together"
        ),
    };
    let (passwords_availability, passwords_agent_availability): (
        Arc<dyn passwords::domain::ports::Availability>,
        Arc<dyn passwords::domain::agent::ports::AgentAvailability>,
    ) = match config.environment {
        Environment::Local => {
            let availability = Arc::new(passwords::outbound::availability::PasswordAvailability {
                flags: passwords::outbound::availability::LocalPasswordsFlags,
                provider_configured: config.openbao_address.value().is_some(),
            });
            (availability.clone(), availability)
        }
        _ => {
            let availability = Arc::new(passwords::outbound::availability::PasswordAvailability {
                flags: flags.clone(),
                provider_configured: config.openbao_address.value().is_some(),
            });
            (availability.clone(), availability)
        }
    };
    // Time tracking writes need `enable-time-tracking` for the caller. A local
    // stack has it on without a PostHog flag, as Passwords does.
    let time_tracking_rollout: Arc<dyn time_tracking::domain::ports::TimeTrackingRollout> =
        match config.environment {
            Environment::Local => Arc::new(time_tracking::outbound::rollout::LocalTimeTracking),
            _ => Arc::new(time_tracking::outbound::rollout::FlaggedTimeTracking(
                flags.clone(),
            )),
        };
    let time_tracking_service = Arc::new(
        time_tracking::domain::service::TimeTrackingServiceImpl::new(
            time_tracking::outbound::pg_time_repo::PgTimeTrackingRepository::new(db.clone()),
            entity_access_service.clone(),
            time_tracking_rollout,
            time_tracking::outbound::kafka_events::BrokerTimeEntryEventPublisher::new(
                macro_event_broker.clone(),
            ),
            time_tracking::outbound::gateway_updates::GatewayTimeTrackingUpdates::new(
                conn_gateway_client.clone(),
                event_broker_tracker.clone(),
            ),
        ),
    );
    let time_tracking_state = time_tracking::inbound::axum_router::TimeTrackingRouterState::new(
        time_tracking_service.clone(),
        entity_access_service.clone(),
        authorization_state.clone(),
    );
    // Summaries read the primary: the screens read them again after each
    // change, and the replica can lag by seconds. Exports read the replica.
    let time_report_service = Arc::new(
        time_tracking::domain::report_service::TimeReportServiceImpl::new(
            time_tracking::outbound::pg_report_repo::PgTimeReportRepository::new(
                db.clone(),
                readonly_db.clone(),
            ),
            entity_access_service.clone(),
            time_tracking::outbound::project_tasks::SystemPropertyProjectTasks::new(
                system_properties_service.clone(),
            ),
        ),
    );
    let time_report_state = time_tracking::inbound::report_router::TimeReportRouterState::new(
        time_report_service.clone(),
        entity_access_service.clone(),
        authorization_state.clone(),
    );

    let passwords_repository = Arc::new(
        passwords::outbound::postgres::PgRepository::new(db.clone())
            .map_err(|_| anyhow::anyhow!("invalid Passwords database pool capacity"))?,
    );
    let passwords_state = passwords::inbound::router::PasswordRouterState {
        service: Arc::new(passwords::domain::service::PasswordService {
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
    let passwords_agent_state = passwords::inbound::agent_router::AgentRouterState {
        service: Arc::new(passwords::domain::agent::service::AgentVaultService {
            vault: passwords_state.service.clone(),
            agents: passwords_repository.clone(),
            requests: passwords_repository,
            channels: Arc::new(crate::outbound::passwords_channels::PgAgentChannels {
                pool: db.clone(),
            }),
            directory: Arc::new(
                crate::outbound::agent_directory::AdmittedAgentDirectory::new(
                    team_agents::domain::admission::AgentAdmission::new(
                        team_agents::outbound::pg_team_agents_repo::PgTeamAgentsRepo::new(
                            db.clone(),
                        ),
                        hosted_runtimes::outbound::pg::PgComputerAgents::new(db.clone()),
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
    let agent_approvals_state = agent_approvals::inbound::router::ApprovalRouterState {
        service: Arc::new(agent_approvals::domain::service::AgentApprovalService {
            repository: Arc::new(
                agent_approvals::outbound::postgres::PgApprovalRepository::new(db.clone()),
            ),
            agents: Arc::new(crate::outbound::agent_approvals::AdmittedApprovalAgents {
                admission: team_agents::domain::admission::AgentAdmission::new(
                    team_agents::outbound::pg_team_agents_repo::PgTeamAgentsRepo::new(db.clone()),
                    hosted_runtimes::outbound::pg::PgComputerAgents::new(db.clone()),
                    agent_credentials::rollout::PgAgentCreators::new(db.clone()),
                ),
            }),
            channels: Arc::new(crate::outbound::agent_approvals::PgApprovalChannels {
                pool: db.clone(),
            }),
            events: Arc::new(
                agent_approvals::outbound::broker::BrokerApprovalEvents::new(
                    macro_event_broker.clone(),
                ),
            ),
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
    consumer_tracker.spawn(crate::released_attachments::run(
        documents_hex::domain::released_attachments::ReleasedAttachmentService::new(
            documents_hex::outbound::pg_released_attachments::PgReleasedAttachmentRepo::new(
                db.clone(),
            ),
            macro_event_broker.clone(),
        ),
        db.clone(),
        consumer_cancellation_token.clone(),
    ));
    let call_service_builder = call_service_builder.with_channel_threads(Arc::new(
        call::outbound::channel_threads::MessageChannelThreads::new(call_root_poster.clone()),
    ));
    let search_term_matching: Arc<dyn search_service::TermMatchingRollout> =
        match config.environment {
            Environment::Local => Arc::new(search_service::LocalTermMatching),
            _ => Arc::new(search_service::FlaggedTermMatching::new(flags.clone())),
        };
    let call_service_builder = call_service_builder.with_programmatic_call_gate(
        call::outbound::programmatic_calls::FlaggedProgrammaticCalls(flags.clone()),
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
        call::inbound::axum_router::RateLimitedCallStarts(call_public_rate_limiter.clone()),
    ));

    consumer_tracker.spawn({
        let service = call_service.clone();
        let cancellation_token = consumer_cancellation_token.clone();
        async move {
            cancellation_token
                .run_until_cancelled(call::inbound::stale_call_sweeper::run_stale_call_sweeper(
                    service,
                    call::inbound::stale_call_sweeper::SWEEP_INTERVAL,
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

    let webhook_repository = webhook::outbound::PgRepository::new(db.clone());
    let webhook_endpoint_scheme_policy = if matches!(env, Environment::Local) {
        webhook::domain::models::WebhookEndpointSchemePolicy::HttpAndHttps
    } else {
        webhook::domain::models::WebhookEndpointSchemePolicy::HttpsOnly
    };
    let webhook_http_client =
        webhook::outbound::ReqwestWebhookDeliveryClient::new_with_endpoint_scheme_policy(
            webhook_endpoint_scheme_policy,
        )
        .context("failed to create webhook HTTP client")?;
    let webhook_service =
        webhook::domain::service::WebhookServiceImpl::new_with_endpoint_scheme_policy(
            webhook_repository.clone(),
            webhook_http_client.clone(),
            webhook_endpoint_scheme_policy,
            macro_event_broker.clone(),
        )
        .with_preview_flag(Arc::new(
            event_stream::outbound::preview_flag::FeatureFlagPreview::new(flags.clone()),
        ));
    let webhook_rate_limiter = RateLimitServiceImpl {
        repo: RedisRateLimitAdapter {
            redis: redis_client.clone(),
        },
    };
    let webhook_state = webhook::inbound::axum_router::WebhookRouterState::new(
        webhook_service,
        webhook_rate_limiter,
        authorization_state.clone(),
    );

    let contacts_service = Arc::new(contacts::domain::service::ContactsDomainService {
        repository: contacts::outbound::repository::DbContactsRepository::new(db.clone()),
        notifier: None::<contacts::outbound::gateway::ConnectionGatewayNotifier>,
    });
    let contact_lists = Arc::new(contacts::outbound::repository::DbContactsRepository::new(
        db.clone(),
    ));
    // Each viewer's `people` rows, GraphQL directory and SSE contact audience
    // come from the legacy graph or the list-aware tables, by the per-viewer
    // `contacts-list-reads` flag; a failed flag read means the legacy graph.
    let contact_reads = Arc::new(contacts::domain::list_reads::FlaggedContactReads::new(
        contacts_service,
        contact_lists.clone(),
        contacts::domain::list_reads::ContactListReads::new(flags.clone()),
    ));
    // Public event streams: this process consumes the public topics, keeps
    // the last two minutes for streams that resume (filled from the two
    // minutes before it started), and fans each event out, resolving its
    // audience once for all local streams.
    let event_stream_feed = Arc::new(event_stream::domain::feed::StreamFeed::unfilled(
        event_stream::domain::feed::FEED_CAPACITY,
        event_stream::domain::feed::FEED_RETENTION,
    ));
    let event_stream_registry = Arc::new(event_stream::domain::registry::Registry::default());
    let event_audience_resolver: Arc<crate::api::context::DssEventAudienceResolver> =
        Arc::new(event_stream::domain::access::AudienceResolver::new(
            event_stream::outbound::entity_access::EntityAccessDirectory::new(
                entity_access_service.clone(),
            ),
            event_stream::outbound::pg_teams::PgTeamDirectory::new(db.clone()),
            crate::outbound::stream_contacts::ContactsStreamChecker::new(contact_reads.clone()),
            crate::outbound::event_stream::InstallationClaims::new(
                github::outbound::pg_installation_claims::PgGithubInstallationClaims::new(
                    db.clone(),
                ),
                PgGithubSyncRepo::new(db.clone()),
            ),
            Arc::new(event_stream::domain::access::AccessCaches::default()),
        ));
    let event_stream_service = event_stream::domain::stream::StreamService::new(
        event_stream_registry.clone(),
        event_audience_resolver.clone(),
        event_stream_feed.clone(),
        Arc::new(event_stream::outbound::preview_flag::FeatureFlagPreview::new(flags.clone())),
        Arc::new(
            event_stream::outbound::stream_limiter::LeaseStreamLimiter::new(
                rate_limit::RedisConcurrencyLimitAdapter {
                    redis: redis_client.clone(),
                },
            ),
        ),
    )
    .with_team_agents(Arc::new(
        crate::outbound::stream_team_agents::TeamAgentStreamChecker::new(
            team_agents::outbound::pg_team_agents_repo::PgTeamAgentsRepo::new(db.clone()),
        ),
    ));
    let sse_stream_state = event_stream::inbound::stream_router::EventStreamRouterState::new(
        event_stream_service,
        crate::outbound::event_stream::RepoBotOwners::new(Arc::new(PgBotsRepo::new(db.clone()))),
        authorization_state.clone(),
    );
    // The email family streams live only once its default-off flag is on.
    let event_stream_switches = Arc::new(event_stream::domain::switches::StreamSwitches::default());
    consumer_tracker.spawn(feature_flags::polling::run(
        Some(flags.clone()),
        feature_flags::polling::DefaultOffFlag {
            key: event_stream::domain::switches::PUBLIC_EVENT_STREAM_EMAIL_FLAG,
            name: "live email event streams",
            context: feature_flags::ServiceContext::new(
                event_stream::domain::switches::STREAM_SWITCHES_CONTEXT,
            ),
            set: {
                let switches = event_stream_switches.clone();
                move |enabled| switches.set_email(enabled)
            },
        },
        consumer_cancellation_token.clone().cancelled_owned(),
    ));
    consumer_tracker.spawn({
        let brokers = config.kafka_brokers.as_ref().to_string();
        let fan_out = event_stream::domain::fan_out::FanOut::new(
            event_stream_registry,
            event_audience_resolver,
            event_stream_feed,
        );
        let cancellation_token = consumer_cancellation_token.clone();
        async move {
            // Carried across restarts: a restart resumes where the last run
            // left off.
            let mut state = event_stream::inbound::stream_consumer::StreamConsumerState::default();
            loop {
                let result = event_stream::inbound::stream_consumer::run_stream_consumer(
                    &brokers,
                    &fan_out,
                    &event_stream_switches,
                    &mut state,
                    cancellation_token.cancelled(),
                )
                .await;
                if cancellation_token.is_cancelled() {
                    break;
                }
                if let Err(error) = result {
                    tracing::error!(error = ?error, "live event stream consumer stopped");
                }
                tokio::select! {
                    biased;
                    _ = cancellation_token.cancelled() => {
                        fan_out.close_all(event_stream::domain::models::CloseReason::Shutdown);
                        break;
                    }
                    _ = tokio::time::sleep(Duration::from_secs(1)) => {}
                }
            }
        }
    });

    let webhook_ingestion_service =
        webhook::domain::ingestion::WebhookEventIngestionServiceImpl::new(
            entity_access_service.clone(),
            webhook_repository.clone(),
            webhook_event_queue.clone(),
        )
        .with_interest(Arc::new(webhook::domain::interest::CachedInterest::new(
            webhook_repository,
        )))
        .with_preview_flag(Arc::new(
            event_stream::outbound::preview_flag::FeatureFlagPreview::new(flags.clone()),
        ))
        .with_audience_directories(
            Arc::new(event_stream::outbound::pg_teams::PgTeamDirectory::new(
                db.clone(),
            )),
            Arc::new(crate::outbound::event_stream::InstallationClaims::new(
                github::outbound::pg_installation_claims::PgGithubInstallationClaims::new(
                    db.clone(),
                ),
                PgGithubSyncRepo::new(db.clone()),
            )),
        );
    let webhook_delivery_repository =
        webhook::outbound::PgWebhookDeliveryRepository::new(db.clone());
    let webhook_delivery_service = webhook::domain::delivery::WebhookEventDeliveryServiceImpl::new(
        webhook_delivery_repository,
        webhook_http_client,
    );
    let webhook_worker = webhook::inbound::worker::WebhookEventWorker::new(
        webhook_event_queue,
        webhook_delivery_service,
    );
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

    let webhook_consumer_brokers = config.kafka_brokers.as_ref().to_string();
    consumer_tracker.spawn({
        let cancellation_token = consumer_cancellation_token.clone();
        async move {
            loop {
                if cancellation_token.is_cancelled() {
                    break;
                }

                tracing::info!("starting webhook event consumer");
                let result = webhook::inbound::kafka_consumer::run_webhook_event_consumer(
                    &webhook_consumer_brokers,
                    webhook_ingestion_service.clone(),
                    cancellation_token.cancelled(),
                )
                .await;

                if cancellation_token.is_cancelled() {
                    break;
                }

                match result {
                    Ok(()) => tracing::error!("webhook event consumer exited unexpectedly"),
                    Err(error) => {
                        tracing::error!(error = ?error, "webhook event consumer exited unexpectedly");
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

    let (timeline_publisher, timeline_delivery) = crate::service::activity::TimelinePublisher::new(
        conn_gateway_client.clone(),
        messages::outbound::connection_gateway::ConnectionGatewayMessages(Arc::new(
            conn_gateway_client.clone(),
        )),
        messages::outbound::entity_access_audience::EntityAccessMessageAudience(
            (*entity_access_service).clone(),
        ),
        messages::domain::timeline_updates::ChannelActivityUpdates::new(
            crate::service::activity::ChannelParticipantAudience(PgChannelsRepo::new(db.clone())),
            messages::outbound::channel_timeline::BrokerChannelTimelinePublisher::new(
                macro_event_broker.clone(),
            ),
        ),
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
        documents_hex::outbound::editing_activity::RedisEditingActivityStore::new(
            redis_client.clone(),
        ),
    );
    consumer_tracker.spawn({
        let cancellation_token = consumer_cancellation_token.clone();
        let activity_repo = crate::service::activity::PgChannelActivityRepo::new(db.clone());
        let activity_realtime = activity::domain::announcements::ActivityAnnouncements::new(
            activity::KafkaActivityRealtimePublisher::new(macro_event_broker.clone()),
            crate::service::activity::EntityAccessActivityAudience::new(
                entity_access_service.clone(),
            ),
        );
        async move {
            let consumer = activity::inbound::kafka_consumer::ActivityConsumer::<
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
                let result = time_tracking::inbound::task_close_consumer::run_task_close_consumer(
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
        let consumer = crm::inbound::call_archived::CallArchivedConsumer::new(
            crm::domain::call_links::CallRecordLinker::new(
                call::domain::service::CallRecordQueryServiceImpl::new(PgCallRepo::new(
                    db.clone(),
                )),
                crm::outbound::call_link::PgCallCrmLinker::new(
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
        let consumer = bots::inbound::profile_consumer::BotProfileConsumer::new(
            bots::domain::profile_fanout::BotProfileFanout::new(
                PgBotsRepo::new(db.clone()),
                bots::outbound::connection_gateway_profiles::ConnectionGatewayBotProfilePublisher::new(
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
    let dictation_state = dictation::inbound::axum_router::DictationRouterState::new(
        dictation::domain::DictationServiceImpl::new(
            dictation::outbound::WhisperTranscriber::new(&config.openai_api_key)?,
            dictation::outbound::SymphoniaRecordingInspector,
            ai_usage::pg_recorder_with_enforcement(db.clone(), config.enable_ai_usage_enforcement),
        ),
        RateLimitServiceImpl {
            repo: RedisRateLimitAdapter {
                redis: redis_client.clone(),
            },
        },
        authorization_state.clone(),
    );
    let task_dedup_service = Arc::new(TaskDedupService::new(
        TextEmbedding3Small::new(openai_api_key),
        PgTaskVectorDb::new(db.clone()),
        CohereReranker::new(cohere_api_key),
        Arc::new(AgentDuplicateJudge::new(
            ai_usage::pg_recorder_with_enforcement(db.clone(), config.enable_ai_usage_enforcement),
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
                Arc::new(notification::outbound::withdrawal::PgNotificationWithdrawal(db.clone())),
            ),
        ),
        ContactsChannelDispatcher::new(Arc::new(contacts::domain::list_writes::ListWritesGate {
            inner: contacts::domain::service::SqsContactsIngress {
                queue: contacts_ingress.queue.clone(),
            },
            writes: contacts::domain::list_writes::ContactListWrites::new(
                config.environment,
                Some(flags.clone()),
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
        .with_agent_direct_messages(Arc::new(channels::domain::agent_dm::AgentDmService::new(
            channels_repo,
            outbound::agent_dm_authorizer::BotServiceDmAuthorizer(bots_service.clone()),
            SpawnedChannelEventDispatcher::new(channel_side_effects.clone()),
        )))
        .with_comment_parent_access(Arc::new(
            channels::outbound::entity_access_comment_parents::EntityAccessCommentParents::new(
                entity_access_service.clone(),
            ),
        ))
        .with_picture_files(
            channels::outbound::static_file_pictures::StaticFileChannelPictures::new(
                static_file_service_client::StaticFileServiceClient::new(
                    config.internal_api_key.to_string(),
                    StaticFileServiceUrl::new()?.to_string(),
                ),
            ),
        ),
    );

    // One message implementation for channels and documents. Committed changes fan
    // out to the broker, the local agent queue, and the parent's own delivery: channel
    // messages keep their notifications, activity, and sharing side effects, send
    // the common `message_update` payload and publish a live timeline update for
    // `channelTimelineUpdates`; document discussions get the common payload and
    // document comment notifications.
    let message_realtime = messages::outbound::connection_gateway::ConnectionGatewayMessages(
        conn_gateway_client.clone(),
    );
    let discussion_delivery = messages::domain::delivery::DiscussionDelivery::new(
        messages::outbound::pg_discussion_context::PgDiscussionContext(db.clone())
            .with_initiatives(
                initiative::domain::lookup::InitiativeLookup::new(
                    initiative::outbound::PgInitiativeRepo::new(db.clone()),
                ),
                properties_service.clone(),
            )
            .with_crm(crm::outbound::lookup::PgCrmParentReader::new(db.clone())),
        messages::outbound::entity_access_audience::EntityAccessMessageAudience(
            (*entity_access_service).clone(),
        ),
        message_realtime.clone(),
        messages::outbound::notification_sender::MessageNotificationSender(
            notification_ingress_service.clone(),
        ),
    )
    .with_sharing(messages::outbound::pg_discussion_context::PgDiscussionContext(db.clone()));
    let annotation_service = Arc::new(messages::domain::annotations::AnnotationService::new(
        macro_db_client::annotations::repository::PgAnnotationRepository(db.clone()),
        (*entity_access_service).clone(),
        discussion_delivery.clone(),
    ));
    let channel_delivery = channels::domain::message_delivery::ChannelMessageDelivery::new(
        PgChannelsRepo::new(db.clone()),
        SpawnedChannelEventDispatcher::new(channel_side_effects.clone()),
        PgChannelReferenceSharePermissions::new(db.clone(), entity_access_service.clone()),
        messages::domain::timeline_updates::ChannelTimelineRealtime::new(
            message_realtime,
            messages::outbound::pg_message_repo::PgMessageRepository::new(db.clone()),
            messages::outbound::channel_timeline::BrokerChannelTimelinePublisher::new(
                macro_event_broker.clone(),
            ),
        ),
        channels::outbound::pg_agent_creations::PgAgentCreations::new(db.clone()),
    );
    let message_service = Arc::new(
        messages::domain::service::MessageService::new(
            messages::outbound::pg_message_repo::PgMessageRepository::new(db.clone())
                .with_initiatives(initiative::domain::lookup::InitiativeLookup::new(
                    initiative::outbound::PgInitiativeRepo::new(db.clone()),
                ))
                .with_crm(crm::outbound::lookup::PgCrmParentReader::new(db.clone())),
            messages::domain::effects::MessageEffects::new(
                messages::outbound::broker::BrokerMessagePublisher::new(macro_event_broker.clone()),
                channel_bots::outbound::conversation::LocalBotPublisher::new(bot_trigger_sender),
                messages::domain::delivery::ParentMessagePublisher::new(
                    channel_delivery,
                    discussion_delivery,
                ),
            ),
        )
        .with_activity(activity::outbound::pg_activity_repo::PgActivityRepo::new(
            db.clone(),
        ))
        .with_group_recipients(channels::domain::group_mentions::ChannelGroupRecipients(
            PgChannelsRepo::new(db.clone()),
        ))
        .with_mention_extractor(lexical_mention_extractor::LexicalMentionExtractor::new(
            lexical_client.clone(),
        ))
        .with_references(
            messages::outbound::entity_access_audience::EntityAccessMessageReferences(
                (*entity_access_service).clone(),
            ),
        )
        .with_media_sizes(
            messages::outbound::static_media_sizes::StaticFileMediaSizes::new(
                static_file_service_client::StaticFileServiceClient::with_timeout(
                    config.internal_api_key.to_string(),
                    StaticFileServiceUrl::new()?.to_string(),
                    std::time::Duration::from_secs(10),
                ),
            ),
        ),
    );
    let message_commands: Arc<dyn messages::domain::api::MessageCommands> = message_service.clone();
    let call_roots: Arc<dyn messages::domain::api::CallRootPoster> = message_service.clone();
    if call_root_poster.set(call_roots).is_err() {
        tracing::error!("the call root poster was set twice");
    }
    let guest_chat_service = Arc::new(
        messages::domain::service::guest_chat::GuestChatService::new(
            message_service.clone(),
            call_service.clone(),
        ),
    );
    let graphql_channel_context = graphql_channel::ChannelGraphqlContext::new(
        message_service.clone(),
        entity_access_service.clone(),
    )
    .with_commands(message_service.clone(), entity_access_service.clone());
    let messages_state = messages::inbound::axum_router::MessagesRouterState {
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
                let result = channels::inbound::teammate_dms_consumer::run_teammate_dms_consumer(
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
        contacts::domain::service::picture_fanout::UserPictureFanout::new(
            contacts::outbound::repository::DbContactsRepository::new(db.clone()),
            contacts::outbound::picture_gateway::ConnectionGatewayPictureNotifier::new(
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
                let result = contacts::inbound::user_picture_consumer::run_user_picture_consumer(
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
    let mut macro_agent_tool_context = ai_tools::build_tool_service_context_from_env(
        db.clone(),
        event_broker_tracker.clone(),
        import_jobs.clone(),
        config.enable_ai_usage_enforcement,
        config.ai_pricing(),
        ai_usage::pg_recorder_with_enforcement(db.clone(), config.enable_ai_usage_enforcement),
        connectors.as_ref(),
        email::outbound::GmailSenderProvider::new(
            gmail_client::GmailClient::without_watch(),
            email::outbound::GmailTokenProviderImpl::lazy(
                redis_client.clone(),
                send_as_auth_client,
            ),
        ),
    )
    .await
    .context("failed to build Macro agent tool context")?;
    // Wire the agent's SendChannelMessage tool to this service's own
    // side-effect pipeline so agent-posted messages share the exact instance
    // used by the HTTP API, including the in-process bot trigger sender (the
    // env builder wires an equivalent pipeline, but without bot triggers).
    macro_agent_tool_context.channel_tool_context =
        ai_tools::build_channel_tool_context_with_dispatcher(
            db.clone(),
            std::sync::Arc::new(SpawnedChannelEventDispatcher::new(
                channel_side_effects.clone(),
            )),
            message_service.clone(),
        );
    let macro_agent_tools = ai_tools::tools_for(ai_tools::AiHost::ChannelBot);
    let conversation_access = Arc::new(
        channel_bots::outbound::conversation::EntityAccessConversation(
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
        documents_hex::outbound::editing_worker_client::ReqwestEditingWorkerClient::from_url(
            AiEditingWorkerUrl::new()?.to_string(),
        ),
    );
    let document_ai_usage =
        ai_usage::pg_recorder_with_enforcement(db.clone(), config.enable_ai_usage_enforcement);
    // Document and canvas AI edits over HTTP share the channel agent's admission.
    let document_ai_editing = Arc::new(documents_hex::domain::ai_editing::AiEditingService::new(
        editing_worker.clone(),
        admission.clone(),
        document_ai_usage.clone(),
    ));
    let rendered_images: Arc<dyn documents_hex::domain::rendered_images::RenderedImageStore> =
        Arc::new(
            documents_hex::outbound::static_file_images::StaticFileRenderedImages::new(
                static_file_service_client::StaticFileServiceClient::new(
                    config.internal_api_key.to_string(),
                    StaticFileServiceUrl::new()?.to_string(),
                ),
            ),
        );
    let canvas_routes = documents_hex::inbound::axum_router::CanvasRouteDeps {
        worker: editing_worker.clone(),
        admission: admission.clone(),
        recorder: document_ai_usage.clone(),
        images: rendered_images.clone(),
    };
    // The spreadsheet tools' engine, for SDK spreadsheet reads and edits.
    let document_spreadsheet =
        Arc::new(documents_hex::domain::spreadsheet::SpreadsheetService::new(
            document_service.clone(),
            editing_worker.clone(),
            config.document_permission_jwt.as_ref().to_string(),
        ));
    let document_spreadsheet_ai_edit = Arc::new(
        documents_hex::domain::spreadsheet::SpreadsheetAiEditService::new(
            document_service.clone(),
            editing_worker.clone(),
            config.document_permission_jwt.as_ref().to_string(),
            admission.clone(),
            document_ai_usage,
        ),
    );
    // The file-document routes read and write what the matching AI tools do.
    let document_files = Arc::new(
        documents_hex::outbound::s3_document_files::S3DocumentFiles::new(
            db.clone(),
            macro_aws_config::s3_client().await,
            config.document_storage_bucket.to_string(),
        ),
    );
    let word_documents = Arc::new(
        documents_hex::domain::word_document::WordDocumentService::new(
            document_service.clone(),
            editing_worker.clone(),
            sync_service_client.clone(),
            document_files.clone(),
            config.document_permission_jwt.as_ref().to_string(),
        ),
    );
    let bot_trigger_router = channel_bots::inbound::BotTriggerRouter::new_with_admission(
        message_service.clone(),
        conversation_access.clone(),
        Arc::new(channel_bots::outbound::AgentLoopResponder::new(
            macro_agent_tool_context,
            macro_agent_tools,
        )),
        Arc::new(
            channel_bots::domain::trigger_detector::MentionOrInferredDetector::new(
                message_service.clone(),
                conversation_access,
                Arc::new(channel_bots::outbound::FastModelTriggerClassifier::new(
                    ai_usage::pg_recorder_with_enforcement(
                        db.clone(),
                        config.enable_ai_usage_enforcement,
                    ),
                )),
            )
            .with_admission(admission.clone()),
        ),
        Arc::new(channel_bots::outbound::CalendarTimeZones::new(Arc::new(
            calendar_events::domain::service::CalendarService::new(
                calendar_events::outbound::pg::PgCalendarRepository::new(readonly_db.clone()),
            ),
        ))),
        Arc::new(channel_bots::outbound::LexicalCommentMarks::new(
            (*lexical_client).clone(),
        )),
        admission,
    );
    bot_trigger_router.spawn(bot_trigger_receiver);

    let channel_bot_webhook_state =
        bots::inbound::channel_webhook_router::ChannelBotWebhookRouterState::new(
            bots_service.clone(),
            message_commands.clone(),
            (*entity_access_service).clone(),
            authorization_state.clone(),
        );

    let slack_limits = slack_integration::domain::models::ImportLimits::default();
    let slack_enabled = config.slack_import_enabled;
    let slack_service = api::context::SlackService::new(
        slack_integration::outbound::pg_slack_import_repo::PgSlackImportRepo::new(
            db.clone(),
            slack_limits,
        ),
        slack_integration::outbound::s3_storage::S3ImportStorage::new(
            macro_aws_config::s3_client().await,
            config.upload_staging_bucket.as_ref().to_owned(),
            slack_limits,
        )
        .map_err(|_| anyhow::anyhow!("invalid Slack import storage configuration"))?,
        slack_integration::outbound::import_ledger::CanonicalImportLedger::new(
            import::outbound::pg_import_repo::PgImportRepo::new(db.clone()),
        ),
        slack_integration::outbound::gateway_notifier::GatewayImportNotifier::new(
            conn_gateway_client.clone(),
        ),
        api::context::SlackAdminAuthorizer(
            entity_access_service.clone(),
            entity_access::outbound::PgAccessRepository::new(db.clone()),
        ),
        Box::new(move |_| slack_enabled),
        slack_limits,
    )?;
    let slack_state = slack_integration::inbound::axum_router::SlackRouterState {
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
    let email_followups = reminders::domain::email_followup::service::EmailFollowupService::new(
        PgRemindersRepo::with_followup_lock_capacity(db.clone(), followup_lock_capacity),
        email_service.clone(),
    );
    let reminders_service =
        reminders::domain::email_followup::reminder_service::EmailRemindersService::new(
            email_followups.clone(),
        )
        .with_entity_access((*entity_access_service).clone());

    let document_creator = documents_hex::domain::create::DocumentCreator::new(
        document_service.clone(),
        markdown_initializer,
        documents_hex::outbound::document_bytes_upload::ReqwestDocumentBytesUploader::default(),
        documents_hex::outbound::mention_tracker::LexicalCommsMentionTracker::new(
            db.clone(),
            lexical_client.clone(),
        ),
    );
    // Forms' ids are their surfaces' ids, so the public surface API asks the
    // forms domain which ids are taken.
    let collab_surface_service = Arc::new(
        collab_surface::outbound::pg_collab_surface_service(
            db.clone(),
            lexical_client.as_ref().clone(),
            sync_service_client.as_ref().clone(),
            config.document_permission_jwt.as_ref().to_string(),
        )
        .with_form_ids(Arc::new(
            forms::outbound::collaborative_layout::RepositoryFormIds::new(Arc::new(
                forms::outbound::pg_forms_repo::PgFormsRepo::new(db.clone()),
            )),
        )),
    );

    let initiative_service = Arc::new(
        InitiativeServiceImpl::new(
            PgInitiativeRepo::new(db.clone()),
            initiative_description::InitiativeDescriptionSurfacesAdapter::new(
                collab_surface_service.clone(),
            ),
            Arc::new(initiative::outbound::resources::ProjectResources::new(
                properties_service.clone(),
                system_properties_service.clone(),
                entity_access_service.clone(),
            )),
        )
        .with_event_publisher(Arc::new(
            initiative::outbound::event_publisher::BrokerInitiativeEventPublisher::new(
                macro_event_broker.clone(),
            ),
        )),
    );

    // Shared by the databases router and the unified entity-mutation router.
    let databases_service = Arc::new(databases::wiring::build_service(
        db.clone(),
        entity_access_service.clone(),
        databases::outbound::gateway_event_publisher::GatewayTableEventPublisher::new(
            conn_gateway_client.as_ref().clone(),
        ),
        macro_event_broker.clone(),
    ));
    let pipeline_service = Arc::new(crm::domain::pipelines::PipelineServiceImpl::new(
        crm::outbound::pipelines::PgPipelineRepo::new(
            db.clone(),
            databases::outbound::pg_cell_store::PgCellStore::new(
                db.clone(),
                properties::outbound::properties_pg_repo::PropertiesPgRepo::new(db.clone()),
            ),
        ),
        databases_service.clone(),
        entity_access_service.clone(),
        crm::outbound::companies_repo::CompaniesRepositoryImpl::new(db.clone()),
    ));

    // Gated per user; the merge publishes the property rows it rewrote.
    let merge_service = Arc::new(
        crm::domain::record_merge::service::RecordMergeService::new(
            crm::outbound::record_merge::PgRecordMergeRepository::new(
                db.clone(),
                databases_service.clone(),
            ),
        )
        .with_gate(Arc::new(crm::outbound::record_merge::FlaggedMerge(
            flags.clone(),
        )))
        .with_effects(Arc::new(crm::outbound::record_merge::PropertyMergeEffects(
            macro_event_broker.clone(),
        )))
        .with_pipeline_access(Arc::new(crm::outbound::record_merge::PipelineGrants(
            entity_access_service.clone(),
        )))
        .with_reference_access(Arc::new(crm::outbound::record_merge::ReferenceGrants::new(
            db.clone(),
            entity_access_service.clone(),
        )))
        .with_notices(Arc::new(crm::outbound::record_merge::SharingNotices(
            notification_ingress_service.clone(),
        ))),
    );

    // Tells a member when an admin stops their mailbox sharing.
    let removal_service = Arc::new(
        crm::domain::mailbox_removal::service::MailboxRemovalService::new(
            crm::outbound::companies_repo::CompaniesRepositoryImpl::new(db.clone()),
        )
        .with_notices(Arc::new(crm::outbound::record_merge::SharingNotices(
            notification_ingress_service.clone(),
        ))),
    );

    let database_webhooks_service = Arc::new(database_webhooks::wiring::build_service(
        db.clone(),
        databases_service.clone(),
        entity_access_service.clone(),
    ));

    let forms_service = Arc::new(forms::wiring::build_service(
        db.clone(),
        databases_service.clone(),
        entity_access_service.clone(),
        forms::outbound::gateway_event_publisher::GatewayFormEventPublisher::new(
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
                .with_source_items_enabled(config.soup_source_items_enabled),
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
            call::domain::service::CallRecordQueryServiceImpl::new(PgCallRepo::new(db.clone())),
            crm_service.clone(),
            GithubPullRequestServiceImpl::new(
                ForeignEntityServiceImpl::new(PgForeignEntityRepo::new(db.clone())),
                PgGithubPullRequestRepo::new(db.clone()),
            ),
        )
        .with_agent_branches(agent_changes::outbound::postgres::PgChangesetRepo::new(
            db.clone(),
        )),
    );

    // SQL predicates and follow-up reads use the primary, matching the catalog
    // versions and writes; replica lag must not select stale rows for an edit.
    let sql_service = databases_sql::DatabasesSql::new(
        databases_service.clone(),
        entity_access_service.clone(),
        primary_entity_soup.clone(),
        contact_reads.clone(),
    );

    // A name typed after a search operator names the people `contactsNamedBy`
    // would, by the same per-viewer reads, run on the replica search reads.
    let search_people_names: Arc<dyn search_service::SearchPeopleNames> =
        Arc::new(search_service::ContactsPeopleNames(Arc::new(
            contacts::domain::list_reads::FlaggedContactReads::new(
                Arc::new(contacts::domain::service::ContactsDomainService {
                    repository: contacts::outbound::repository::DbContactsRepository::new(
                        readonly_db.clone(),
                    ),
                    notifier: None::<contacts::outbound::gateway::ConnectionGatewayNotifier>,
                }),
                Arc::new(contacts::outbound::repository::DbContactsRepository::new(
                    readonly_db.clone(),
                )),
                contacts::domain::list_reads::ContactListReads::new(flags.clone()),
            ),
        )));

    // Directory refreshes follow contacts_invalidation immediately after writes.
    // Keep membership, lists and names on the primary, matching the legacy
    // contacts read. Lists come from the list-aware tables whichever store
    // chose the contacts. The people typed text names (`contactsNamedBy`) are
    // read through the same per-viewer reads.
    let graphql_contacts_context = graphql_contacts::ContactsGraphqlContext::new(
        Arc::new(
            contacts::domain::service::directory::ContactsDirectoryService::new(
                contact_reads.clone(),
                contact_lists,
                contacts::outbound::names::DbContactNames::new(db.clone()),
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
                    .with_source_items_enabled(config.soup_source_items_enabled),
                frecency_service.clone(),
                service::email_previews::ConsistentEmailPreviewReader::new(
                    ReadonlyEmailPreviewAdapter(email_service.clone()),
                    readonly_email_service.clone(),
                ),
                channels,
                call::domain::service::CallRecordQueryServiceImpl::new(PgCallRepo::new(
                    replica.clone(),
                )),
                // The Sales views' activity edges probe every record of the scope;
                // read them from the replica, like the rest of the list. Record
                // and access reads stay on the primary.
                crm::domain::service::CrmServiceImpl::new(
                    crm::outbound::companies_repo::CompaniesRepositoryImpl::new(db.clone())
                        .with_activity_edges_replica(readonly_pool::ReadOnlyPool(replica.clone())),
                    crm::outbound::no_op_resolver::NoOpCompanyMetadataResolver,
                ),
                GithubPullRequestServiceImpl::new(
                    ForeignEntityServiceImpl::new(PgForeignEntityRepo::new(replica.clone())),
                    PgGithubPullRequestRepo::new(replica.clone()),
                ),
            )
            .with_favorites(favorites_service.clone())
            .with_agent_branches(
                agent_changes::outbound::postgres::PgChangesetRepo::new(replica.clone()),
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

    let activity_realtime_service = Arc::new(activity::ActivityRealtimeConsumerService::new(
        activity::ActivityTopicConsumer::from_env(config.kafka_brokers.as_ref()).map_err(
            |error| anyhow::anyhow!("failed to create realtime activity topic consumer: {error:?}"),
        )?,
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

    // Every replica reads every live channel timeline update and hands it to its
    // own subscribers from memory: no database read per subscriber. The topic is
    // opened by the task, not here: this service starts and serves everything
    // else while the topic cannot be read, and refuses its subscriptions.
    let channel_timeline_fanout = Arc::new(ChannelTimelineFanout::new(
        messages::outbound::channel_timeline::ChannelTimelineTopic::new(
            config.kafka_brokers.as_ref(),
        ),
        graphql_channel::GraphqlChannelTimelineUpdate::shared,
    ));
    consumer_tracker.spawn({
        let service = Arc::clone(&channel_timeline_fanout);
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

                let retry_after = match &result {
                    Err(ChannelTimelineFanoutError::Open(_)) => CHANNEL_TIMELINE_REOPEN_INTERVAL,
                    Err(ChannelTimelineFanoutError::Receive(_)) | Ok(()) => Duration::from_secs(1),
                };
                let _ = result.inspect_err(|error| {
                    tracing::error!(error = ?error, "channel timeline update consumer stopped");
                });

                tokio::select! {
                    biased;
                    _ = cancellation_token.cancelled() => break,
                    _ = tokio::time::sleep(retry_after) => {}
                }
            }
        }
    });

    // Every process hears every agent mail hint published after it starts and
    // fans it out to that agent's mailbox subscribers here. Live updates are
    // best effort: a consumer that cannot be built is retried here and never
    // fails startup; subscribers read the mailbox again whenever they
    // resubscribe.
    let agent_mail_realtime = Arc::new(agent_mail_realtime::domain::AgentMailRealtime::default());
    consumer_tracker.spawn({
        let service = Arc::clone(&agent_mail_realtime);
        let brokers = config.kafka_brokers.as_ref().to_string();
        let cancellation_token = consumer_cancellation_token.clone();
        async move {
            loop {
                let result =
                    match agent_mail_realtime::outbound::AgentMailTopicConsumer::from_env(&brokers)
                    {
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
        Arc::new(password_realtime::domain::PasswordVaultRealtime::default());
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
                    match password_realtime::outbound::VaultTopicConsumer::from_env(&brokers) {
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
    let ai_usage_realtime = ai_billing::composition::pg_ai_usage_realtime(
        db.clone(),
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
                        let listener = ai_billing::outbound::PgUsageChangeListener::connect(&db).await?;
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
        let session_repo = agent_session::outbound::postgres::PgAgentSessionRepo::new(
            db.clone(),
            owned_entity_registrar.clone(),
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
                let result = fanout_service
                    .run_entity_update_consumer(
                        &brokers,
                        &soup_realtime::outbound::agent_sessions::AgentSessionPullRequestLookup(
                            session_repo.clone(),
                        ),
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
            macro_service_urls::AppServiceUrl::new()?,
        ),
    ));
    let user_api_key_service = Arc::new(UserApiKeyServiceImpl::new(PgUserApiKeysRepo::new(
        db.clone(),
    )));
    // The GraphQL own-calendar feed reads the primary, like the REST calendar
    // routes: a `refresh_calendar` poke goes out as the write commits, and the
    // delta it triggers would find nothing on a lagging replica, leaving the
    // change unseen until some later poke. Range reads share the pool so a
    // page cannot overwrite what a delta already applied with older rows.
    let calendar_read_service = Arc::new(calendar_events::domain::service::CalendarService::new(
        calendar_events::outbound::pg::PgCalendarRepository::new(db.clone()),
    ));
    let graphql_calendar_context = graphql_calendar::CalendarGraphqlContext::new(
        calendar_read_service.clone(),
        Arc::new(
            calendar_events::domain::changes::CalendarChangeService::new(
                calendar_events::outbound::pg::PgCalendarRepository::new(db.clone()),
            ),
        ),
    );
    // Team policy reads use the primary so a sharing downgrade cannot be
    // served from a lagging replica.
    let calendar_state = CalendarRouterState::new(
        Arc::new(
            calendar_events::domain::service::CalendarService::new(
                calendar_events::outbound::pg::PgCalendarRepository::new(db.clone()),
            )
            .with_team_sharing_enabled(config.calendar_team_sharing_enabled),
        ),
        authorization_state.clone(),
    );
    // Join requests write, so they use the primary like the team policy reads.
    let calendar_join_request_state =
        calendar_events::inbound::join_request_router::CalendarJoinRequestRouterState::new(
            Arc::new(
                calendar_events::domain::join_requests::CalendarJoinRequestServiceImpl::new(
                    calendar_events::outbound::pg::PgCalendarRepository::new(db.clone()),
                    calendar_events::outbound::notification_notifier::NotificationCalendarJoinRequestNotifier::new(
                        (*notification_ingress_service).clone(),
                    ),
                    calendar_events::outbound::gateway_refresh::GatewayCalendarRefresh::new(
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
            calendar_events::outbound::calendar_service_mutations::CalendarServiceMutations::new(
                macro_service_urls::CalendarServiceUrl::new()
                    .context("calendar service url")?
                    .to_string(),
                config.internal_api_key.to_string(),
            ),
        ),
        Arc::new(
            calendar_events::domain::changes::CalendarChangeService::new(
                calendar_events::outbound::pg::PgCalendarRepository::new(db.clone()),
            ),
        ),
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
            reminders::domain::email_followup::dispatch::EmailReminderDispatch::new(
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
            calendar_events::outbound::pg::PgCalendarRepository::new(db.clone()),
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

    let api_key_search_buckets: Arc<dyn search_service::SearchTokenBuckets> =
        Arc::new(RedisRateLimitAdapter {
            redis: redis_client
                .get_connection_manager_lazy(redis::aio::ConnectionManagerConfig::new())
                .context("failed to configure the search allowance's redis connection")?,
        });
    let redis_sha_client = Arc::new(Redis::new(redis_client));

    let document_purger = Arc::new(documents_hex::domain::purge::DocumentPurger::new(
        documents_hex::outbound::document_purge::LegacyDocumentPurgeRepository::new(db.clone()),
        documents_hex::outbound::document_purge::SqsDocumentPurgeQueue::new(sqs_client.clone()),
        documents_hex::outbound::document_purge::RedisDocxPartReferences::new(
            redis_sha_client.clone(),
        ),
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
    let feed_triggers: Arc<dyn attention_feed::domain::ports::FeedTriggers> = Arc::new(
        attention_feed::outbound::triggers::RealtimeFeedTriggers::new(
            websocket_notification_consumer_service.clone(),
            activity_realtime_service.clone(),
            soup_realtime_service.clone(),
        ),
    );
    let feed_viewers: Arc<dyn attention_feed::inbound::viewers::FeedViewerResolver> = Arc::new(
        attention_feed::inbound::viewers::EntityAccessFeedViewers(entity_access_service.clone()),
    );
    let graphql_work_feed_context = complete_graph::WorkFeedGraphqlContext::new(
        work_feed::domain::service::WorkFeedServiceImpl::new(
            attention_feed::outbound::soup::SoupCandidateSource::new(
                soup_service.clone(),
                Arc::new(email_service.clone()),
            )
            .with_committed_reads(primary_entity_soup.clone()),
            attention_feed::outbound::notifications::ReaderFeedNotifications::new(
                graphql_notification_reader.clone(),
            ),
            attention_feed::outbound::mail::EmailFeedMail::new(Arc::new(email_service.clone())),
            attention_feed::outbound::signals::SoupRealtimeFeedSignals::new(
                KafkaSoupRealtimePublisher::new(macro_event_broker.clone()),
            ),
        ),
        feed_triggers.clone(),
        feed_viewers.clone(),
    );
    let graphql_notification_inbox_context = complete_graph::NotificationInboxGraphqlContext::new(
        notification_inbox::domain::service::NotificationInboxServiceImpl::new(
            attention_feed::outbound::soup::SoupCandidateSource::new(
                soup_service.clone(),
                Arc::new(email_service.clone()),
            )
            .with_committed_reads(primary_entity_soup.clone()),
            attention_feed::outbound::notifications::ReaderFeedNotifications::new(
                graphql_notification_reader.clone(),
            ),
            attention_feed::outbound::mail::EmailFeedMail::new(Arc::new(email_service.clone())),
            attention_feed::outbound::signals::SoupRealtimeFeedSignals::new(
                KafkaSoupRealtimePublisher::new(macro_event_broker.clone()),
            ),
            // Clears are stored on the primary, with the notification state
            // they change.
            notification::outbound::bulk_action::PgBulkActions::new(db.clone()),
            notification_inbox::outbound::gateway_clear_updates::GatewayClearUpdates::new(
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

    let sync_sessions =
        sync_router::session::SyncSessionFactory::new(SyncServiceUrl::new()?.as_ref().parse()?)?;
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
    let api_context = ApiContext {
        search_term_matching,
        search_lanes: Arc::new(search_service::SearchLanes::new(
            search_service::LanePolicy::DEFAULT,
        )),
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
        access_requests_state: access_requests::inbound::axum_router::AccessRequestsRouterState {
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
            databases_sql::view_rows::DatabaseViewRows::new(
                databases_service.clone(),
                databases::outbound::pg_view_rows::PgViewRows::new(db.clone()),
            ),
            entity_access_service.clone(),
            graphql_soup::soup_item_loader(
                primary_entity_soup.clone(),
                Arc::new(email_service.clone()),
                entity_access_service.as_ref().clone(),
            ),
        ),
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
        email_focus_reader: Arc::new(email::domain::focus::FocusQueries::new(
            email::outbound::FocusPgRepository(readonly_db.clone()),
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
                Arc::new(team_agents::domain::oversight::AgentOversight::new(
                    team_agents::outbound::pg_team_agents_repo::PgTeamAgentsRepo::new(db.clone()),
                    Some(flags.clone()),
                    team_agents::outbound::email_service_mail::EmailServiceMailReader::new(
                        &macro_service_urls::EmailServiceUrl::new()?,
                        config.internal_api_key.to_string(),
                    )
                    .map_err(|error| anyhow::anyhow!("{error:?}"))?,
                    team_agents::outbound::billing_model_costs::BillingAgentModelCosts(
                        ai_billing::outbound::PgUsageReader::new(db.clone()),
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
        graphql_channel_context,
        graphql_calendar_context,
        graphql_calendar_mutation_context,
        initiative_service: initiative_service.clone(),
        project_template_applications: Arc::new(project_templates::outbound::application::PgProjectApplications::new(db.clone())),
        whole_day_dates: properties::outbound::whole_day_dates::whole_day_dates(
            matches!(config.environment, Environment::Local),
            Some(flags.clone()),
        ),
        initiative_state: InitiativeRouterState::new(
            initiative_service,
            entity_access_service.clone(),
            authorization_state.clone(),
        ),
        initiative_activity_state:
            initiative::inbound::axum_router::InitiativeActivityRouterState::new(
                Arc::new(initiative::domain::history::InitiativeHistory::new(
                    activity::outbound::pg_activity_repo::PgActivityRepo::new(readonly_db.clone()),
                    entity_access_service.clone(),
                    properties_service.clone(),
                )),
                entity_access_service.clone(),
                authorization_state.clone(),
            ),
        sql_state: databases_sql::inbound::axum_router::SqlRouterState::new(
            sql_service,
            authorization_state.clone(),
        ),
        databases_state: databases::inbound::axum_router::DatabasesRouterState::new(
            databases_service,
            entity_access_service.clone(),
            authorization_state.clone(),
        ),
        database_webhooks_state:
            database_webhooks::inbound::axum_router::DatabaseWebhooksRouterState::new(
                database_webhooks_service,
                entity_access_service.clone(),
                authorization_state.clone(),
            ),
        forms_state: forms::inbound::axum_router::FormsRouterState::new(
            forms_service,
            entity_access_service.clone(),
            authorization_state.clone(),
        ),
        database_starter_state: databases::inbound::starter_router::DatabaseStarterRouterState::new(
            Arc::new(databases::domain::starter::DatabaseStarterServiceImpl::new(
                databases::outbound::pg_starter::PgDatabaseStarterRepo::new(
                    db.clone(),
                    properties::outbound::properties_pg_repo::PropertiesPgRepo::new(db.clone()),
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
        channel_timeline_subscriptions: graphql_channel::ChannelTimelineSubscriptions::new(
            move |user_id| channel_timeline_fanout.subscribe(user_id).ok(),
        ),
        ai_usage_subscriptions: graphql_ai_usage::ai_usage_subscriptions(ai_usage_realtime),
        graphql_notification_reader,
        graphql_notification_writer,
        graphql_active_notification_ids_context:
            complete_graph::ActiveNotificationIdsGraphqlContext::new(
                notification::domain::active_notification_ids::ActiveNotificationIdService::new(
                    notification::outbound::active_notification_ids::PgActiveNotificationIdRepository(
                        readonly_db.clone(),
                    ),
                    model_notifications::NotifEvent::EVENT_TYPES,
                ),
            ),
        // GraphQL reads the activity log through the readonly pool; the
        // Kafka consumer's writer-pool repo above is separate on purpose.
        activity_reader: complete_graph::ActivityPortReader::new(Arc::new(
            activity::domain::visible_reads::VisibleActivityReads::new(
                activity::outbound::pg_activity_repo::PgActivityRepo::new(readonly_db.clone()),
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
                documents_hex::domain::presentation::PresentationService::new(
                    document_files.clone(),
                )
                .with_images(rendered_images),
            ),
            word_documents,
            designs: Arc::new(documents_hex::domain::design::DesignService::new(
                document_files.clone(),
            )),
            photoshop_documents: Arc::new(documents_hex::domain::photoshop::PhotoshopService::new(
                document_files.clone(),
            )),
            illustrator_documents: Arc::new(
                documents_hex::domain::illustrator::IllustratorService::new(document_files),
            ),
            document_permission_jwt_secret: config.document_permission_jwt.as_ref().to_string(),
            non_user_owners,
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
        bots_state: bots::inbound::axum_router::BotsRouterState::new(
            bots_service.clone(),
            (*entity_access_service).clone(),
            authorization_state.clone(),
        ),
        harnesses_state: harnesses::inbound::axum_router::HarnessesRouterState::new(
            harnesses_service,
            authorization_state.clone(),
        ),
        channel_bot_webhook_state,
        call_state,
        call_webhook_state,
        call_public_rate_limiter,
        sync_stream_budget,
        sync_stream_switch,
        docx_live,
        webhook_state,
        sse_stream_state,
        call_internal_state,
        cal_webhook_state,
        entity_access_management_service,
        pipeline_state: crm::inbound::pipelines::PipelineRouterState {
            service: pipeline_service,
            access: entity_access_service.clone(),
            authorization: authorization_state.clone(),
        },
        merge_state: crm::inbound::record_merge::MergeRouterState {
            merges: merge_service,
            entity_access: entity_access_service.clone(),
            authorization: authorization_state.clone(),
        },
        removal_state: crm::inbound::mailbox_removal::RemovalRouterState {
            removals: removal_service,
            entity_access: entity_access_service.clone(),
            authorization: authorization_state.clone(),
        },
        pipeline_workflow_state: crm::inbound::pipeline_workflows::PipelineWorkflowRouterState {
            workflows: pipeline_workflows,
            transfer: crm_transfer,
            authorization: authorization_state.clone(),
        },
        crm_state: crm::inbound::axum_router::CrmRouterState {
            service: Arc::new(crm_service),
            stage_service: Arc::new(crm::domain::stages::CrmStageServiceImpl::new(
                crm::outbound::companies_repo::CompaniesRepositoryImpl::new(db.clone()),
            )),
            entity_access_service: entity_access_service.clone(),
            authorization_state: authorization_state.clone(),
        },
        owned_purge_state,
    };

    #[cfg(feature = "delete_document_worker")]
    {
        let editing_worker_client = Arc::new(
            documents_hex::outbound::editing_worker_client::ReqwestEditingWorkerClient::from_url(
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

    let server_result = api::setup_and_serve(api_context).await;

    // Stops and resumes of call recordings answered before the shutdown
    // finish their media steps on their own tasks.
    tracing::info!("finishing call recording changes");
    call_service.finish_recording_changes().await;

    tracing::info!("stopping event consumers");
    consumer_cancellation_token.cancel();
    consumer_tracker.close();
    consumer_tracker.wait().await;
    tracing::info!("event consumers stopped");

    // Running imports stop at their next checkpoint and hand their runs over.
    import_jobs.hand_over().await;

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

const EVENT_BROKER_DRAIN_TIMEOUT: Duration = Duration::from_secs(10);

/// How long to wait before opening the channel timeline topic again, while it
/// does not exist or its brokers do not answer.
const CHANNEL_TIMELINE_REOPEN_INTERVAL: Duration = Duration::from_secs(10);
