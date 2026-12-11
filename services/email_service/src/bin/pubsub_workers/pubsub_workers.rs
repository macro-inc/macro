#![recursion_limit = "256"]
use anyhow::Context;
use document_storage_service_client::DocumentStorageServiceClient;
use email_api_client_outbound::GmailApiClientRepository;
use email_service::composition::workers::CrmMetadataResolver;
use email_service::config::Config;
use email_service::outbound::email_api::{
    EmailServiceTokenSource, GmailApi, RateBudget, RedisGmailRequestGate,
};
use email_service::util::redis::RedisClient;
use email_types::email::service::pubsub::LinkManagerLane;
use macro_entrypoint::{MacroEntrypoint, shutdown_signal};
use macro_env::Environment;
use notification_core::service::SqsNotificationIngress;
use notification_outbound::queue::SqsQueue;
use service_urls::StaticFileServiceUrl;
use service_urls::{
    AuthServiceRpcIdentity, AuthServiceRpcUrl, ConnectionGatewayUrl, DocumentStorageServiceUrl,
};
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use static_file_service_client::StaticFileServiceClient;
use std::sync::Arc;
use std::time::Duration;
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use {
    macro_event_broker_core::MacroEventBrokerService,
    macro_event_broker_outbound::kafka_event_publisher::KafkaEventPublisher,
};
use {
    system_properties_core::service::SystemPropertiesServiceImpl,
    system_properties_outbound::pgpool::PgSystemPropertiesRepository,
};

const EVENT_BROKER_DRAIN_TIMEOUT: Duration = email_service::shutdown::EVENT_BROKER_DRAIN;

fn compose_email_api(
    db: PgPool,
    subscription_topic: String,
    auth_service_client: authentication_service_rpc::client::AuthRpcClient,
    redis_conn: redis::aio::MultiplexedConnection,
    gate_conn: redis::aio::ConnectionManager,
    sqs_client: sqs_client::SQS,
    rate_budget: RateBudget,
) -> GmailApi {
    GmailApi::new(
        GmailApiClientRepository::from_subscription_topic(subscription_topic),
        EmailServiceTokenSource::new(db, redis_conn, auth_service_client, sqs_client),
        RedisGmailRequestGate::new(gate_conn, rate_budget),
    )
}

#[tokio::main]
#[tracing::instrument(err)]
async fn main() -> anyhow::Result<()> {
    MacroEntrypoint::default().init();
    let env = Environment::new_or_prod();

    let aws_config = macro_aws_config::get_macro_aws_config().await;

    let s3_client = s3_client::S3::new(macro_aws_config::s3_client().await);

    let secretsmanager_client = secretsmanager_client::SecretsManager::new(
        aws_sdk_secretsmanager::Client::new(&aws_config),
    );

    // Parse our configuration from the environment, then resolve any secret-manager backed values.
    let config = Config::from_env()
        .context("expected to be able to generate config")?
        .resolve_remote_secrets(env, &secretsmanager_client)
        .await
        .context("expected to be able to resolve config secrets")?;

    let (min_connections, max_connections): (u32, u32) = match config.environment {
        Environment::Production => (3, 15),
        Environment::Develop => (1, 10),
        Environment::Local => (1, 10),
    };

    let (min_connections_backfill, max_connections_backfill): (u32, u32) = match config.environment
    {
        Environment::Production => (3, 25),
        Environment::Develop => (1, 30),
        Environment::Local => (1, 50),
    };

    // all non-backfill workers share a connection pool
    let db = PgPoolOptions::new()
        .min_connections(min_connections)
        .max_connections(max_connections)
        .connect(&config.macro_db_url)
        .await
        .context("could not connect to db")?;

    let db_backfill = PgPoolOptions::new()
        .min_connections(min_connections_backfill)
        .max_connections(max_connections_backfill)
        .connect(&config.macro_db_url)
        .await
        .context("could not connect to backfill db")?;

    // CRM population gets a pool of its own, one connection per population
    // worker, so it never waits for or takes a connection inbox sync or
    // backfill needs. Its sessions are named for pg_stat_activity.
    let db_crm_population = PgPoolOptions::new()
        .min_connections(0)
        .max_connections(config.crm_population_queue_workers.max(1))
        .connect_with(
            config
                .macro_db_url
                .parse::<sqlx::postgres::PgConnectOptions>()
                .context("could not parse the database url")?
                .application_name("email-crm-population"),
        )
        .await
        .context("could not connect to crm population db")?;

    let gmail_queue_aws_config = macro_aws_config::get_macro_aws_config().await;

    let gmail_inbox_sync_queue = macro_queues::GmailInboxSyncQueue::new();
    let gmail_inbox_sync_retry_queue = macro_queues::GmailInboxSyncRetryQueue::new();
    let gmail_ops_queue = macro_queues::GmailOpsQueue::new();
    let gmail_ops_retry_queue = macro_queues::GmailOpsRetryQueue::new();
    let backfill_queue = macro_queues::EmailBackfillQueue::new();
    let crm_cleanup_queue = macro_queues::EmailCrmCleanupQueue::new();
    let crm_population_queue = macro_queues::EmailCrmPopulationQueue::new();
    let email_scheduled_queue = macro_queues::EmailScheduledQueue::new();
    let sfs_uploader_queue = macro_queues::SfsUploaderQueue::new();
    let sfs_delete_queue = macro_queues::SfsDeleteQueue::new();
    let link_manager_queue = macro_queues::LinkManagerQueue::new();
    let link_maintenance_queue = macro_queues::LinkMaintenanceQueue::new();
    let contacts_queue = macro_queues::ContactsQueue::new();
    let notification_queue = macro_queues::NotificationIngressQueue::new();
    let search_event_queue = macro_queues::SearchEventQueue::new();

    let sqs_client = sqs_client::SQS::new(aws_sdk_sqs::Client::new(&gmail_queue_aws_config))
        .gmail_inbox_sync_queue(&gmail_inbox_sync_queue)
        .gmail_inbox_sync_retry_queue(&gmail_inbox_sync_retry_queue)
        .gmail_ops_queue(&gmail_ops_queue)
        .gmail_ops_retry_queue(&gmail_ops_retry_queue)
        .email_backfill_queue(&backfill_queue)
        .email_crm_cleanup_queue(&crm_cleanup_queue)
        .email_crm_population_queue(&crm_population_queue)
        .email_scheduled_queue(&email_scheduled_queue)
        .sfs_uploader_queue(&sfs_uploader_queue)
        .sfs_delete_queue(&sfs_delete_queue)
        .email_link_manager_queue(&link_manager_queue)
        .email_link_maintenance_queue(&link_maintenance_queue)
        .search_event_queue(&search_event_queue);

    let worker_cancellation_token = CancellationToken::new();
    let worker_tracker = TaskTracker::new();
    let event_broker_tracker = TaskTracker::new();

    worker_tracker.spawn(email_service::backfill_outbox::run(
        db.clone(),
        sqs_client.clone(),
        worker_cancellation_token.clone(),
    ));
    let macro_event_broker = MacroEventBrokerService::new(
        KafkaEventPublisher::new(config.kafka_brokers.as_ref())
            .context("failed to create kafka event publisher")?,
        macro_event_broker_outbound::spawner::TrackedSpawner::new(event_broker_tracker.clone()),
    );

    let flag_settings = email_service::outlook_flags::flag_settings(&config)?;
    let flags =
        email_service::outlook_flags::flag_client(&flag_settings, config.posthog_api_key.as_ref())?;
    let flag_refresh = flag_settings.refresh();
    let contacts_ingress = Arc::new(email_service::composition::contacts_producer(
        aws_sdk_sqs::Client::new(&gmail_queue_aws_config),
        contacts_queue.to_string(),
        Some(flags.clone()),
        flag_refresh,
    ));

    // One message per receive: messages are processed one at a time and only the one in
    // progress renews its visibility, so the rest of a batch would time out behind a long
    // mailbox purge and be processed again by another worker.
    let link_manager_worker = sqs_worker::SQSWorker::new(
        aws_sdk_sqs::Client::new(&gmail_queue_aws_config),
        link_manager_queue.to_string(),
        1,
        config.queue_wait_time_seconds,
    );
    // The maintenance lane gets consumers of its own, so the daily removal sweep's
    // purges never hold the consumer a person's removal waits for.
    let link_maintenance_worker = sqs_worker::SQSWorker::new(
        aws_sdk_sqs::Client::new(&gmail_queue_aws_config),
        link_maintenance_queue.to_string(),
        1,
        config.queue_wait_time_seconds,
    );

    let scheduled_worker = sqs_worker::SQSWorker::new(
        aws_sdk_sqs::Client::new(&gmail_queue_aws_config),
        email_scheduled_queue.to_string(),
        config.queue_max_messages,
        config.queue_wait_time_seconds,
    );

    #[cfg(feature = "sfs_map")]
    let sfs_uploader_workers = (0..config.sfs_uploader_workers)
        .map(|_| {
            sqs_worker::SQSWorker::new(
                aws_sdk_sqs::Client::new(&gmail_queue_aws_config),
                sfs_uploader_queue.to_string(),
                config.queue_max_messages,
                config.queue_wait_time_seconds,
            )
        })
        .collect::<Vec<_>>();

    #[cfg(feature = "sfs_delete")]
    let sfs_delete_worker = sqs_worker::SQSWorker::new(
        aws_sdk_sqs::Client::new(&gmail_queue_aws_config),
        sfs_delete_queue.to_string(),
        config.queue_max_messages,
        config.queue_wait_time_seconds,
    );

    let backfill_workers = (0..config.backfill_queue_workers)
        .map(|_| {
            sqs_worker::SQSWorker::new(
                aws_sdk_sqs::Client::new(&gmail_queue_aws_config),
                backfill_queue.to_string(),
                config.backfill_queue_max_messages,
                config.queue_wait_time_seconds,
            )
        })
        .collect::<Vec<_>>();

    let crm_cleanup_workers = (0..config.crm_cleanup_queue_workers)
        .map(|_| {
            sqs_worker::SQSWorker::new(
                aws_sdk_sqs::Client::new(&gmail_queue_aws_config),
                crm_cleanup_queue.to_string(),
                config.crm_cleanup_queue_max_messages,
                config.queue_wait_time_seconds,
            )
        })
        .collect::<Vec<_>>();

    // One message per receive: a population worker holds a fleet slot for it.
    let crm_population_workers = (0..config.crm_population_queue_workers)
        .map(|_| {
            sqs_worker::SQSWorker::new(
                aws_sdk_sqs::Client::new(&gmail_queue_aws_config),
                crm_population_queue.to_string(),
                1,
                config.queue_wait_time_seconds,
            )
        })
        .collect::<Vec<_>>();

    let gmail_ops_workers = (0..config.gmail_ops_queue_workers)
        .map(|_| {
            sqs_worker::SQSWorker::new(
                aws_sdk_sqs::Client::new(&gmail_queue_aws_config),
                gmail_ops_queue.to_string(),
                config.gmail_ops_queue_max_messages,
                config.queue_wait_time_seconds,
            )
        })
        .collect::<Vec<_>>();

    let gmail_ops_retry_workers = (0..config.gmail_ops_retry_queue_workers)
        .map(|_| {
            sqs_worker::SQSWorker::new(
                aws_sdk_sqs::Client::new(&gmail_queue_aws_config),
                gmail_ops_retry_queue.to_string(),
                config.gmail_ops_retry_queue_max_messages,
                config.queue_wait_time_seconds,
            )
        })
        .collect::<Vec<_>>();

    let inbox_sync_workers = (0..config.inbox_sync_queue_workers)
        .map(|_| {
            sqs_worker::SQSWorker::new(
                aws_sdk_sqs::Client::new(&gmail_queue_aws_config),
                gmail_inbox_sync_queue.to_string(),
                config.inbox_sync_queue_max_messages,
                config.queue_wait_time_seconds,
            )
        })
        .collect::<Vec<_>>();

    let inbox_sync_retry_workers = (0..config.inbox_sync_retry_queue_workers)
        .map(|_| {
            sqs_worker::SQSWorker::new(
                aws_sdk_sqs::Client::new(&gmail_queue_aws_config),
                gmail_inbox_sync_retry_queue.to_string(),
                config.inbox_sync_retry_queue_max_messages,
                config.queue_wait_time_seconds,
            )
        })
        .collect::<Vec<_>>();

    let internal_rpc_credentials = macro_rpc::tls::InternalRpcCredentials::load()
        .context("failed to load internal RPC credentials (INTERNAL_RPC_CERTIFICATE, INTERNAL_RPC_PRIVATE_KEY, INTERNAL_RPC_CA_BUNDLE)")?;
    // Report our own certificate's expiry for as long as this process runs.
    let _internal_rpc_certificate_expiry =
        macro_rpc::tls::report_certificate_expiry(&internal_rpc_credentials.certificate_pem)
            .context("INTERNAL_RPC_CERTIFICATE is not a readable certificate")?;
    let auth_service_client = authentication_service_rpc::client::AuthRpcClient::connect(
        &AuthServiceRpcUrl::new()?,
        &AuthServiceRpcIdentity::new()?,
        &internal_rpc_credentials,
    )
    .context("failed to build the authentication service client")?;

    let redis_inner_client = redis::Client::open(config.redis_uri.as_ref())
        .inspect(|client| {
            client
                .get_connection()
                .map(|_| tracing::info!("initialized redis connection"))
                .inspect_err(|e| {
                    tracing::error!(error=?e, "failed to connect to redis");
                })
                .ok();
        })
        .context("failed to connect to redis")?;

    let ingress_queue = SqsQueue::new(
        aws_sdk_sqs::Client::new(&aws_config),
        notification_queue.to_string(),
    );
    let notification_ingress_service = Arc::new(SqsNotificationIngress {
        queue: ingress_queue,
    });

    let redis_client = RedisClient::new(redis_inner_client, config.redis_rate_limit_window_secs);

    // One long-lived multiplexed connection shared by both token sources;
    // cloning it is an Arc bump, not a new TCP dial per provider call.
    let redis_conn = redis_client
        .inner
        .get_multiplexed_async_connection()
        .await
        .context("failed to get multiplexed redis connection for token sources")?;
    let gate_conn = redis_client
        .inner
        .get_connection_manager()
        .await
        .context("failed to get reconnecting redis connection for the gmail request gates")?;

    let email_api_live = compose_email_api(
        db.clone(),
        config.gmail_gcp_queue.to_string(),
        auth_service_client.clone(),
        redis_conn.clone(),
        gate_conn.clone(),
        sqs_client.clone(),
        RateBudget::Live,
    );
    let email_api_sync = compose_email_api(
        db.clone(),
        config.gmail_gcp_queue.to_string(),
        auth_service_client.clone(),
        redis_conn.clone(),
        gate_conn.clone(),
        sqs_client.clone(),
        RateBudget::Sync,
    );
    // The IMAP engine runs in this process: its account actors, IDLE watches
    // and admitted submissions share the workers' tracker and shutdown, so the
    // drain below covers them.
    let engine = email_service::composition::imap_engine(
        &config,
        Arc::new(email_service::outbound::imap_notifier::InProcessImapNotifier::new(db.clone())),
        worker_tracker.clone(),
        worker_cancellation_token.clone(),
    )
    .await?;
    worker_tracker.spawn(imap_engine_core::inbound_ports::ImapRuntime::run(
        engine.clone(),
    ));
    let imap_gateway = email_service::composition::imap_gateway(engine.clone(), db.clone());
    // Live and import ingestion have separate admission. The shared gateway
    // keeps interactive admission for commands and draft materialization.
    let imap_ingestion = imap_gateway
        .clone()
        .with_operation_class(imap_engine_core::models::OperationClass::Ingestion);
    let imap_import = imap_gateway
        .clone()
        .with_operation_class(imap_engine_core::models::OperationClass::Import);
    let outlook_repository =
        email_api_client_outbound::OutlookApiClientRepository::with_gate(Arc::new(
            email_service::outbound::email_api::RedisMicrosoftRequestGate::new(
                redis_conn.clone(),
                email_api_client_outbound::microsoft_gate::RequestBudget::Live,
            ),
        ))?;
    let outlook_credentials = email_core::mailbox::credentials::MailboxCredentials::new(
        email_outbound::mailbox_pg::PgMailboxSync::new(
            db.clone(),
            email_core::models::UserProvider::Outlook,
        ),
        email_service::outbound::email_api::MicrosoftCredentialsClient(auth_service_client.clone()),
    );
    let outlook_api = email_api_client_core::service::mailbox::MailboxApiService::new(
        outlook_repository.clone(),
        outlook_credentials.clone(),
        // Admission is applied to each actual Graph request by the injected gate.
        email_api_client_core::ports::AlwaysAllowRateLimiter,
    );
    let mailbox_repository = email_outbound::mailbox_pg::PgMailboxSync::new(
        db.clone(),
        email_core::models::UserProvider::Outlook,
    )
    .with_imports_paused(config.outlook_imports_paused);
    if config.outlook_sync_enabled {
        let outlook_import_api = email_api_client_core::service::mailbox::MailboxApiService::new(
            email_api_client_outbound::OutlookApiClientRepository::with_gate(Arc::new(
                email_service::outbound::email_api::RedisMicrosoftRequestGate::new(
                    redis_conn.clone(),
                    email_api_client_outbound::microsoft_gate::RequestBudget::Import,
                ),
            ))?,
            outlook_credentials,
            email_api_client_core::ports::AlwaysAllowRateLimiter,
        );
        // Newest-first imports and the live pass beside them follow
        // `enable-outlook-import-live-pass`.
        let feature_flags = flags.clone();
        let live_import_pass = email_core::mailbox::live_pass::LiveImportPass::default();
        let switch = live_import_pass.clone();
        worker_tracker.spawn(email_service::outlook_flags::run(
            feature_flags,
            email_service::outlook_flags::ServiceFlag {
                key: email_service::outlook_flags::LIVE_IMPORT_PASS_FLAG,
                context: email_service::outlook_flags::OUTLOOK_SYNC_CONTEXT,
                name: "outlook import live pass",
                set: move |on| switch.set(on),
            },
            flag_refresh,
            worker_cancellation_token.clone(),
        ));
        // Reading Recoverable Items, and settling mail found there as
        // deleted for good, follows `enable-outlook-recoverable-items`.
        let recoverable_items = email_core::mailbox::recoverable_items::RecoverableItems::default();
        let switch = recoverable_items.clone();
        worker_tracker.spawn(email_service::outlook_flags::run(
            flags.clone(),
            email_service::outlook_flags::ServiceFlag {
                key: email_service::outlook_flags::RECOVERABLE_ITEMS_FLAG,
                context: email_service::outlook_flags::OUTLOOK_SYNC_CONTEXT,
                name: "outlook recoverable items",
                set: move |on| switch.set(on),
            },
            flag_refresh,
            worker_cancellation_token.clone(),
        ));
        let mailbox_sync = email_core::mailbox::MailboxSyncService::new(
            mailbox_repository.clone(),
            email_service::outbound::email_api::ProviderMailboxGateway(outlook_api.clone()),
            email_service::outbound::email_api::ProviderMailboxGateway(outlook_import_api),
            mailbox_repository.clone(),
        )
        .with_live_import_pass(live_import_pass)
        .with_recoverable_items(recoverable_items);
        worker_tracker.spawn(email_service::mailbox_sync_worker::run_health(
            email_core::mailbox::progress::MailboxProgressService::new(
                mailbox_repository.clone(),
                mailbox_sync.import_tally(),
            ),
            redis_client.clone(),
            worker_cancellation_token.clone(),
        ));
        worker_tracker.spawn(email_service::mailbox_sync_worker::run(
            mailbox_sync,
            worker_cancellation_token.clone(),
        ));
    }
    let email_api_backfill = compose_email_api(
        db_backfill.clone(),
        config.gmail_gcp_queue.to_string(),
        auth_service_client.clone(),
        redis_conn,
        gate_conn,
        sqs_client.clone(),
        RateBudget::Backfill,
    );

    let sfs_client = StaticFileServiceClient::new(
        config.internal_api_key.to_string(),
        StaticFileServiceUrl::new()?.to_string(),
    );

    if config.outlook_sync_enabled {
        worker_tracker.spawn(email_service::mailbox_sync_worker::run_contacts(
            email_core::mailbox::contacts::AddressBookService::new(
                mailbox_repository.clone(),
                email_service::outbound::email_api::ProviderMailboxGateway(outlook_api.clone()),
                email_service::outbound::contact_photos::ContactPhotoStore {
                    db: db.clone(),
                    sfs: sfs_client.clone(),
                },
            ),
            worker_cancellation_token.clone(),
        ));
    }

    let dss_client = DocumentStorageServiceClient::new(
        config.internal_api_key.to_string(),
        DocumentStorageServiceUrl::new()?.to_string(),
    );

    let connection_gateway_client = connection_gateway_client::client::ConnectionGatewayClient::new(
        config.internal_api_key.to_string(),
        ConnectionGatewayUrl::new()?.to_string(),
    );
    // Stalled removals finish once `enable-email-link-removal-recovery` is on.
    let removal_recovery = email_core::mailbox::lifecycle::RemovalRecovery::default();
    worker_tracker.spawn(email_service::outlook_flags::run(
        flags.clone(),
        email_service::outlook_flags::ServiceFlag {
            key: email_service::outlook_flags::REMOVAL_RECOVERY_FLAG,
            context: email_service::outlook_flags::INBOX_LIFECYCLE_CONTEXT,
            name: "inbox removal recovery",
            set: {
                let switch = removal_recovery.clone();
                move |on| switch.set(on)
            },
        },
        flag_refresh,
        worker_cancellation_token.clone(),
    ));
    worker_tracker.spawn(email_service::mailbox_sync_worker::run_lifecycle(
        email_service::composition::inbox_lifecycle(
            engine.clone(),
            outlook_repository,
            db.clone(),
            auth_service_client.clone(),
            sqs_client.clone(),
            connection_gateway_client.clone(),
        )
        .with_removal_recovery(removal_recovery),
        worker_cancellation_token.clone(),
    ));

    let system_properties_service = Arc::new(SystemPropertiesServiceImpl::new(
        PgSystemPropertiesRepository::new(db.clone()),
    ));

    // The CRM crate's company-metadata resolver is consulted by
    // `crm_service.populate_contact` on `crm_domain_directory` misses and by
    // the enrichment worker for pending entries other binaries leave behind.
    // Resolve public homepage metadata with the SSRF-safe unfurl fetcher.
    let unfurl_service = Arc::new(unfurl_core::service::UnfurlServiceImpl::new(
        unfurl_outbound::ReqwestUnfurlFetcher::new()
            .context("failed to build ReqwestUnfurlFetcher")?,
    ));
    let metadata_resolver = CrmMetadataResolver::new(unfurl_service);

    let crm_service = crm_core::service::CrmServiceImpl::new(
        crm_outbound::companies_repo::CompaniesRepositoryImpl::new(db.clone()),
        metadata_resolver.clone(),
    );
    worker_tracker.spawn(email_service::crm_enrichment_worker::run(
        crm_service.clone(),
        worker_cancellation_token.clone(),
    ));

    // Backfill workers run against a dedicated pool to keep their writes
    // off the primary worker pool. CRM writes that are part of the backfill
    // flow route through `db_backfill` too.
    let crm_service_backfill = crm_core::service::CrmServiceImpl::new(
        crm_outbound::companies_repo::CompaniesRepositoryImpl::new(db_backfill.clone()),
        metadata_resolver.clone(),
    );
    // Contact population runs on its own pool and workers.
    let crm_service_population = crm_core::service::CrmServiceImpl::new(
        crm_outbound::companies_repo::CompaniesRepositoryImpl::new(db_crm_population.clone()),
        metadata_resolver,
    );
    worker_tracker.spawn(email_service::email_policy_worker::run(
        crm_service_backfill.clone(),
        worker_cancellation_token.clone(),
    ));
    worker_tracker.spawn(email_service::email_policy_worker::run_previews(
        crm_service_backfill.clone(),
        worker_cancellation_token.clone(),
    ));

    if config.outlook_sync_enabled {
        worker_tracker.spawn(email_service::mailbox_sync_worker::run_watches(
            email_core::mailbox::watches::MailboxWatchService::new(
                mailbox_repository.clone(),
                email_service::outbound::email_api::ProviderMailboxGateway(outlook_api.clone()),
                service_urls::EmailServiceUrl::new_for_environment(env)?.to_string(),
            ),
            worker_cancellation_token.clone(),
        ));
    }
    worker_tracker.spawn(email_service::composition::workers::run_label_refresh(
        db.clone(),
        email_api_live.clone(),
        sqs_client.clone(),
        worker_cancellation_token.clone(),
    ));
    worker_tracker.spawn(email_service::mailbox_sync_worker::run_settings(
        email_core::mailbox::settings::MailboxSettingsService::new(
            mailbox_repository.clone(),
            email_service::outbound::mailbox_settings::ProviderMailboxSettings {
                db: db.clone(),
                imap: imap_ingestion.clone(),
                gmail: email_api_live.clone(),
                outlook: outlook_api.clone(),
            },
        )
        .with_outlook_runtime(config.outlook_sync_enabled, config.outlook_writes_enabled),
        worker_cancellation_token.clone(),
    ));
    if config.outlook_writes_enabled {
        worker_tracker.spawn(email_service::mailbox_sync_worker::run_commands(
            email_core::mailbox::commands::MailboxCommandService::new(
                mailbox_repository.clone(),
                email_service::outbound::email_api::ProviderMailboxGateway(outlook_api.clone()),
            ),
            worker_cancellation_token.clone(),
        ));
    }
    worker_tracker.spawn(email_service::mailbox_sync_worker::run_attachment_cleanup(
        email_core::attachment_cleanup::DraftObjectCleanup {
            repository: email_outbound::EmailPgRepo::new(
                db.clone(),
                std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(db.clone())),
            ),
            storage: email_service::outbound::draft_attachment_storage::DraftAttachmentS3 {
                s3: s3_client.clone(),
                bucket: config.attachment_bucket.to_string(),
            },
        },
        worker_cancellation_token.clone(),
    ));
    let draft_content = Arc::new(email_core::mailbox::drafts::content::DraftContentService {
        repository: email_outbound::EmailPgRepo::new(
            db.clone(),
            std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(db.clone())),
        ),
        bytes: email_service::outbound::mailbox_drafts::MailboxDraftContent {
            provider: email_service::outbound::attachment_access::ProviderAttachmentBytes {
                imap: imap_gateway.clone(),
                s3: s3_client.clone(),
                bucket: config.attachment_bucket.to_string(),
                gmail: email_service::outbound::email_api::GmailAttachmentGateway(
                    email_api_live.clone(),
                ),
                outlook: email_service::outbound::email_api::ProviderMailboxGateway(
                    outlook_api.clone(),
                ),
            },
            s3: s3_client.clone(),
            bucket: config.attachment_bucket.to_string(),
        },
        access: entity_access_core::service::EntityAccessServiceImpl::new(
            entity_access_outbound::PgAccessRepository::new(db.clone()),
        ),
    });
    worker_tracker.spawn(email_service::mailbox_sync_worker::run_transfers(
        email_core::draft_transfer::DraftRetirementService {
            repository: email_outbound::EmailPgRepo::new(
                db.clone(),
                std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(db.clone())),
            ),
            gateway: email_service::outbound::email_api::ProviderMailboxGateway(
                outlook_api.clone(),
            ),
            writes_enabled: config.outlook_writes_enabled,
        },
        worker_cancellation_token.clone(),
    ));
    let read_receipts = email_service::composition::read_receipts(db.clone(), env)?;
    worker_tracker.spawn(email_service::mailbox_sync_worker::run_drafts(
        email_core::mailbox::drafts::MailboxDraftService::new(
            mailbox_repository.clone(),
            email_service::outbound::email_api::ProviderMailboxGateway(outlook_api.clone()),
            email_core::read_receipts::ReadReceiptMaterializer::new(
                draft_content.clone(),
                read_receipts.clone(),
            ),
        )
        .with_writes_enabled(config.outlook_writes_enabled),
        worker_cancellation_token.clone(),
    ));
    let imap_flags = email_service::composition::imap_enrollment(flags.clone());
    worker_tracker.spawn(email_service::imap_runtime::recover(
        email_core::mailbox::imap_connection::ImapConnectionService {
            repository: email_service::outbound::imap_connection::PgImapConnections(db.clone()),
            gateway: email_service::outbound::imap_connection::ImapConnectionClient::new(
                engine.clone(),
                email_service::composition::imap_provider_hints(),
            ),
            enrollment: imap_flags.clone(),
        },
        worker_cancellation_token.clone(),
    ));
    let imap_repository = email_outbound::mailbox_pg::PgMailboxSync::new(
        db.clone(),
        email_core::models::UserProvider::Imap,
    );
    worker_tracker.spawn(email_service::imap_runtime::catch_up(
        email_core::mailbox::imap_catchup::ImapCatchupService(
            email_outbound::imap_catchup_pg::PgImapCatchup(db.clone()),
        ),
        worker_cancellation_token.clone(),
    ));
    worker_tracker.spawn(email_service::mailbox_sync_worker::run(
        email_core::mailbox::MailboxSyncService::new(
            imap_repository.clone(),
            imap_ingestion.clone(),
            imap_import,
            imap_repository.clone(),
        ),
        worker_cancellation_token.clone(),
    ));
    worker_tracker.spawn(email_service::mailbox_sync_worker::run_settings(
        email_core::mailbox::settings::MailboxSettingsService::new(
            imap_repository.clone(),
            email_service::outbound::mailbox_settings::ProviderMailboxSettings {
                db: db.clone(),
                imap: imap_ingestion.clone(),
                gmail: email_api_live.clone(),
                outlook: outlook_api.clone(),
            },
        ),
        worker_cancellation_token.clone(),
    ));
    worker_tracker.spawn(email_service::mailbox_sync_worker::run_commands(
        email_core::mailbox::commands::MailboxCommandService::new(
            imap_repository.clone(),
            imap_gateway.clone(),
        ),
        worker_cancellation_token.clone(),
    ));
    worker_tracker.spawn(email_service::mailbox_sync_worker::run_drafts(
        email_core::mailbox::drafts::MailboxDraftService::new(
            imap_repository.clone(),
            imap_gateway.clone(),
            email_core::read_receipts::ReadReceiptMaterializer::new(
                draft_content.clone(),
                read_receipts.clone(),
            ),
        ),
        worker_cancellation_token.clone(),
    ));
    // Recovery has its own singleton cursor and shares the ordinary worker
    // pool with catch-up; neither loop owns a maintenance connection.
    worker_tracker.spawn(
        email_service::mailbox_sync_worker::run_parked_work_recovery(
            email_core::mailbox::parked_work_recovery::ParkedWorkRecoveryService(
                mailbox_repository.clone(),
            ),
            worker_cancellation_token.clone(),
        ),
    );
    worker_tracker.spawn(email_service::mailbox_sync_worker::run_projections(
        email_core::mailbox::projection::MailboxProjectionService::new(
            mailbox_repository,
            email_service::outbound::mailbox_projection::MailboxEffects {
                db: db.clone(),
                attachments: email_service::outbound::attachment_access::ProviderAttachmentBytes {
                    imap: imap_ingestion.clone(),
                    outlook: email_service::outbound::email_api::ProviderMailboxGateway(
                        outlook_api,
                    ),
                    gmail: email_service::outbound::email_api::GmailAttachmentGateway(
                        email_api_live.clone(),
                    ),
                    s3: s3_client.clone(),
                    bucket: config.attachment_bucket.to_string(),
                },
                invitations: email_outbound::invitation_pg::InvitationPgRepository(db.clone()),
                broker: macro_event_broker.clone(),
                notification: notification_ingress_service.clone(),
                contacts: contacts_ingress.clone(),
                queue: sqs_client.clone(),
                crm_population: email_service::outbound::crm_population::requests(
                    redis_client.clone(),
                    sqs_client.clone(),
                ),
                gateway: connection_gateway_client.clone(),
                dss: dss_client.clone(),
                sfs: sfs_client.clone(),
                properties: system_properties_service.clone(),
                notifications_enabled: config.notifications_enabled,
            },
        ),
        worker_cancellation_token.clone(),
    ));

    // Reading Gmail's label list for a push that records no message change
    // follows `enable-gmail-label-change-reads`.
    let label_change_reads = email_core::mailbox::inbox_sync::LabelChangeReads::default();
    let switch = label_change_reads.clone();
    worker_tracker.spawn(email_service::outlook_flags::run(
        flags.clone(),
        email_service::outlook_flags::ServiceFlag {
            key: email_service::outlook_flags::LABEL_CHANGE_READS_FLAG,
            context: email_service::outlook_flags::GMAIL_INBOX_SYNC_CONTEXT,
            name: "gmail label change reads",
            set: move |on| switch.set(on),
        },
        flag_refresh,
        worker_cancellation_token.clone(),
    ));

    // process user inbox updates from gmail inbox_sync queue, triggered by update pubsub messages from Google
    for worker in inbox_sync_workers {
        let db_inbox_sync = db.clone();
        let sqs_client_inbox_sync = sqs_client.clone();
        let contacts_ingress_inbox_sync = contacts_ingress.clone();
        let email_api_inbox_sync = email_api_sync.clone();
        let redis_client_inbox_sync = redis_client.clone();
        let notification_ingress_service_inbox_sync = notification_ingress_service.clone();
        let sfs_client_inbox_sync = sfs_client.clone();
        let connection_gateway_client_inbox_sync = connection_gateway_client.clone();
        let dss_client_inbox_sync = dss_client.clone();
        let system_properties_service_inbox_sync = system_properties_service.clone();
        let crm_service_inbox_sync = crm_service.clone();
        let macro_event_broker_inbox_sync = macro_event_broker.clone();
        let label_change_reads_inbox_sync = label_change_reads.clone();
        let cancellation_token = worker_cancellation_token.clone();
        worker_tracker.spawn(async move {
            email_service::pubsub::inbox_sync::worker::run_worker_with_cancellation(
                db_inbox_sync,
                worker,
                sqs_client_inbox_sync,
                contacts_ingress_inbox_sync,
                email_api_inbox_sync,
                redis_client_inbox_sync,
                notification_ingress_service_inbox_sync,
                sfs_client_inbox_sync,
                connection_gateway_client_inbox_sync,
                dss_client_inbox_sync,
                system_properties_service_inbox_sync,
                crm_service_inbox_sync,
                macro_event_broker_inbox_sync,
                config.notifications_enabled,
                label_change_reads_inbox_sync,
                false,
                cancellation_token,
            )
            .await;
        });
    }
    tracing::info!(
        num_workers = config.inbox_sync_queue_workers,
        "inbox_sync workers started"
    );

    // separate queue for retries to avoid backups for large inbox updates that hit gmail api rate limit
    for worker in inbox_sync_retry_workers {
        let db_inbox_sync = db.clone();
        let sqs_client_inbox_sync = sqs_client.clone();
        let contacts_ingress_inbox_sync = contacts_ingress.clone();
        let email_api_inbox_sync = email_api_sync.clone();
        let redis_client_inbox_sync = redis_client.clone();
        let notification_ingress_service_inbox_sync = notification_ingress_service.clone();
        let sfs_client_inbox_sync = sfs_client.clone();
        let connection_gateway_client_inbox_sync = connection_gateway_client.clone();
        let dss_client_inbox_sync = dss_client.clone();
        let system_properties_service_inbox_sync = system_properties_service.clone();
        let crm_service_inbox_sync = crm_service.clone();
        let macro_event_broker_inbox_sync = macro_event_broker.clone();
        let label_change_reads_inbox_sync = label_change_reads.clone();
        let cancellation_token = worker_cancellation_token.clone();
        worker_tracker.spawn(async move {
            email_service::pubsub::inbox_sync::worker::run_worker_with_cancellation(
                db_inbox_sync,
                worker,
                sqs_client_inbox_sync,
                contacts_ingress_inbox_sync,
                email_api_inbox_sync,
                redis_client_inbox_sync,
                notification_ingress_service_inbox_sync,
                sfs_client_inbox_sync,
                connection_gateway_client_inbox_sync,
                dss_client_inbox_sync,
                system_properties_service_inbox_sync,
                crm_service_inbox_sync,
                macro_event_broker_inbox_sync,
                config.notifications_enabled,
                label_change_reads_inbox_sync,
                true,
                cancellation_token,
            )
            .await;
        });
    }
    tracing::info!(
        num_workers = config.inbox_sync_retry_queue_workers,
        "inbox_sync retry workers started"
    );

    // process async gmail operations (label changes, block/unblock sender, etc.)
    for worker in gmail_ops_workers {
        let db_gmail_ops = db.clone();
        let sqs_client_gmail_ops = sqs_client.clone();
        let email_api_gmail_ops = email_api_live.clone();
        let cancellation_token = worker_cancellation_token.clone();
        worker_tracker.spawn(async move {
            email_service::pubsub::gmail_ops::worker::run_worker_with_cancellation(
                db_gmail_ops,
                worker,
                sqs_client_gmail_ops,
                email_api_gmail_ops,
                false,
                cancellation_token,
            )
            .await;
        });
    }
    tracing::info!(
        num_workers = config.gmail_ops_queue_workers,
        "gmail_ops workers started"
    );

    // separate queue for retries to avoid backups for rate-limited gmail operations
    for worker in gmail_ops_retry_workers {
        let db_gmail_ops = db.clone();
        let sqs_client_gmail_ops = sqs_client.clone();
        let email_api_gmail_ops = email_api_live.clone();
        let cancellation_token = worker_cancellation_token.clone();
        worker_tracker.spawn(async move {
            email_service::pubsub::gmail_ops::worker::run_worker_with_cancellation(
                db_gmail_ops,
                worker,
                sqs_client_gmail_ops,
                email_api_gmail_ops,
                true,
                cancellation_token,
            )
            .await;
        });
    }
    tracing::info!(
        num_workers = config.gmail_ops_retry_queue_workers,
        "gmail_ops retry workers started"
    );

    // backfill user emails upon signup
    for worker in backfill_workers {
        let db_backfill = db_backfill.clone();
        let sqs_client_backfill = sqs_client.clone();
        let contacts_ingress_backfill = contacts_ingress.clone();
        let email_api_backfill = email_api_backfill.clone();
        let redis_client_backfill = redis_client.clone();
        let notification_ingress_service_backfill = notification_ingress_service.clone();
        let sfs_client_backfill = sfs_client.clone();
        let connection_gateway_client_backfill = connection_gateway_client.clone();
        let dss_client_backfill = dss_client.clone();
        let system_properties_service_backfill = system_properties_service.clone();
        let crm_service_backfill = crm_service_backfill.clone();
        let macro_event_broker_backfill = macro_event_broker.clone();
        let cancellation_token = worker_cancellation_token.clone();
        worker_tracker.spawn(async move {
            email_service::pubsub::backfill::worker::run_worker_with_cancellation(
                db_backfill,
                worker,
                sqs_client_backfill,
                contacts_ingress_backfill,
                email_api_backfill,
                redis_client_backfill,
                notification_ingress_service_backfill,
                sfs_client_backfill,
                connection_gateway_client_backfill,
                dss_client_backfill,
                system_properties_service_backfill,
                crm_service_backfill,
                macro_event_broker_backfill,
                config.notifications_enabled,
                cancellation_token,
            )
            .await;
        });
    }
    tracing::info!(
        num_workers = config.backfill_queue_workers,
        "backfill workers started"
    );

    for worker in crm_population_workers {
        worker_tracker.spawn(
            email_service::pubsub::crm_population::worker::run_worker_with_cancellation(
                db_crm_population.clone(),
                worker,
                sqs_client.clone(),
                redis_client.clone(),
                crm_service_population.clone(),
                worker_cancellation_token.clone(),
            ),
        );
    }
    tracing::info!(
        num_workers = config.crm_population_queue_workers,
        "crm population workers started"
    );

    // nightly crm cleanup: pages crm_cleanup_candidates and depopulates
    // contacts whose links no longer have messages with them
    for worker in crm_cleanup_workers {
        let db_crm_cleanup = db_backfill.clone();
        let sqs_client_crm_cleanup = sqs_client.clone();
        let crm_service_crm_cleanup = crm_service_backfill.clone();
        let cancellation_token = worker_cancellation_token.clone();
        worker_tracker.spawn(async move {
            email_service::pubsub::crm_cleanup::worker::run_worker_with_cancellation(
                db_crm_cleanup,
                worker,
                sqs_client_crm_cleanup,
                crm_service_crm_cleanup,
                cancellation_token,
            )
            .await;
        });
    }
    tracing::info!(
        num_workers = config.crm_cleanup_queue_workers,
        "crm cleanup workers started"
    );

    // link_manager operations: removals, health probes, inbox subscriptions and
    // contacts, one consumer per lane
    for (lane, worker) in [
        (LinkManagerLane::Interactive, link_manager_worker),
        (LinkManagerLane::Maintenance, link_maintenance_worker),
    ] {
        let db_link_manager = db.clone();
        let email_api_link_manager = match lane {
            LinkManagerLane::Interactive => email_api_live.clone(),
            LinkManagerLane::Maintenance => email_api_sync.clone(),
        };
        let imap_gateway_link_manager = match lane {
            LinkManagerLane::Interactive => imap_gateway.clone(),
            LinkManagerLane::Maintenance => imap_ingestion.clone(),
        };
        let auth_service_client_link_manager = auth_service_client.clone();
        let redis_client_link_manager = redis_client.clone();
        let sqs_client_link_manager = sqs_client.clone();
        let crm_service_link_manager = crm_service.clone();
        let connection_gateway_client_link_manager = connection_gateway_client.clone();
        let notification_ingress_service_link_manager = notification_ingress_service.clone();
        let macro_event_broker_link_manager = macro_event_broker.clone();
        let contacts_ingress_link_manager = contacts_ingress.clone();
        let cancellation_token = worker_cancellation_token.clone();
        worker_tracker.spawn(async move {
            email_service::pubsub::link_manager::worker::run_worker_with_cancellation(
                lane,
                worker,
                db_link_manager,
                email_api_link_manager,
                imap_gateway_link_manager,
                auth_service_client_link_manager,
                redis_client_link_manager,
                sqs_client_link_manager,
                crm_service_link_manager,
                connection_gateway_client_link_manager,
                notification_ingress_service_link_manager,
                macro_event_broker_link_manager,
                contacts_ingress_link_manager,
                cancellation_token,
            )
            .await;
        });
    }

    let db_scheduled = db.clone();
    let email_api_scheduled = email_api_live;
    let s3_client_scheduled = s3_client.clone();
    let attachment_bucket_scheduled = config.attachment_bucket.to_string();
    let macro_event_broker_scheduled = macro_event_broker.clone();
    let sqs_client_scheduled = sqs_client.clone();
    let contacts_ingress_scheduled = contacts_ingress.clone();
    let cancellation_token = worker_cancellation_token.clone();
    // send scheduled emails
    worker_tracker.spawn(async move {
        email_service::pubsub::scheduled::worker::run_worker_with_cancellation(
            email_service::pubsub::scheduled::worker::context(
                scheduled_worker,
                db_scheduled,
                email_api_scheduled,
                draft_content,
                s3_client_scheduled,
                attachment_bucket_scheduled,
                macro_event_broker_scheduled,
                read_receipts,
                sqs_client_scheduled,
                contacts_ingress_scheduled,
            ),
            cancellation_token,
        )
        .await;
    });

    #[cfg(feature = "sfs_map")]
    {
        for worker in sfs_uploader_workers {
            let db_sfs_uploader = db.clone();
            let sfs_client_sfs_uploader = sfs_client.clone();
            let connection_gateway_client_sfs_uploader = connection_gateway_client.clone();
            let cancellation_token = worker_cancellation_token.clone();
            // upload user contact images to sfs from contact sync
            worker_tracker.spawn(async move {
                email_service::pubsub::sfs_uploader::worker::run_worker_with_cancellation(
                    worker,
                    db_sfs_uploader,
                    sfs_client_sfs_uploader,
                    connection_gateway_client_sfs_uploader,
                    cancellation_token,
                )
                .await;
            });
        }
        tracing::info!(
            num_workers = config.sfs_uploader_workers,
            "sfs uploader workers started"
        );
    }

    #[cfg(feature = "sfs_delete")]
    {
        let db_sfs_delete = db.clone();
        let sfs_client_sfs_delete = sfs_client.clone();
        let cancellation_token = worker_cancellation_token.clone();
        // delete orphaned sfs attachments
        worker_tracker.spawn(async move {
            email_service::pubsub::sfs_deleter::worker::run_worker_with_cancellation(
                sfs_delete_worker,
                db_sfs_delete,
                sfs_client_sfs_delete,
                cancellation_token,
            )
            .await;
        });
        tracing::info!("sfs delete worker started");
    }

    tracing::info!("All workers started successfully");

    shutdown_signal().await;

    worker_cancellation_token.cancel();
    worker_tracker.close();
    tracing::info!("Waiting for email workers to stop");
    // One deadline for the whole drain, inside the ECS stop timeout: a unit
    // still running past it is left to its lease, as after a hard kill.
    match tokio::time::timeout(email_service::shutdown::WORKER_DRAIN, worker_tracker.wait()).await {
        Ok(()) => tracing::info!("Email workers stopped"),
        Err(_) => tracing::warn!(
            timeout_seconds = email_service::shutdown::WORKER_DRAIN.as_secs(),
            "Email workers exceeded the shutdown drain"
        ),
    }

    event_broker_tracker.close();
    tracing::info!("Waiting for event broker publishes to drain");
    match tokio::time::timeout(EVENT_BROKER_DRAIN_TIMEOUT, event_broker_tracker.wait()).await {
        Ok(()) => tracing::info!("Event broker publishes drained"),
        Err(error) => tracing::warn!(
            error = ?error,
            timeout_seconds = EVENT_BROKER_DRAIN_TIMEOUT.as_secs(),
            "Timed out waiting for event broker publishes to drain"
        ),
    }

    tracing::info!("Shutdown signal received, exiting gracefully...");

    Ok(())
}
