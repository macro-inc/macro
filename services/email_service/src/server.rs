//! The service's composition root: reads config and wires every adapter and
//! domain service into the HTTP server.

use crate::api;
use crate::composition::api::{ApiDependencies, api_context};
use anyhow::Context;
use document_storage_service_client::DocumentStorageServiceClient;
use macro_auth::middleware::decode_jwt::JwtValidationArgs;
use macro_env::Environment;
use service_urls::{
    AuthServiceRpcIdentity, AuthServiceRpcUrl, ConnectionGatewayUrl, DocumentStorageServiceUrl,
    StaticFileServiceUrl,
};
use sqlx::postgres::PgPoolOptions;
use static_file_service_client::StaticFileServiceClient;
use std::time::Duration;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;
use {
    macro_event_broker_core::MacroEventBrokerService,
    macro_event_broker_outbound::kafka_event_publisher::KafkaEventPublisher,
};

/// Build the service from the environment and serve until shutdown.
// Not a `pub async fn`: see CS-73.
pub fn run() -> impl Future<Output = anyhow::Result<()>> {
    run_server()
}

async fn run_server() -> anyhow::Result<()> {
    let env = Environment::new_or_prod();

    let aws_config = macro_aws_config::get_macro_aws_config().await;

    let s3_client = s3_client::S3::new(macro_aws_config::s3_client().await);

    let secretsmanager_client = secretsmanager_client::SecretsManager::new(
        aws_sdk_secretsmanager::Client::new(&aws_config),
    );

    // Parse our configuration from the environment, then resolve any secret-manager backed values.
    let config = crate::config::Config::from_env()
        .context("expected to be able to generate config")?
        .resolve_remote_secrets(env, &secretsmanager_client)
        .await
        .context("expected to be able to resolve config secrets")?;

    // At most 200 API pool connections across ten production replicas.
    let (min_connections, max_connections): (u32, u32) = match config.environment {
        Environment::Production => (3, 20),
        Environment::Develop => (1, 10),
        Environment::Local => (1, 10),
    };

    let db = PgPoolOptions::new()
        .min_connections(min_connections)
        .max_connections(max_connections)
        .connect(&config.macro_db_url)
        .await
        .context("could not connect to db")?;

    let gmail_inbox_sync_queue = macro_queues::GmailInboxSyncQueue::new();
    let gmail_inbox_sync_retry_queue = macro_queues::GmailInboxSyncRetryQueue::new();
    let gmail_ops_queue = macro_queues::GmailOpsQueue::new();
    let backfill_queue = macro_queues::EmailBackfillQueue::new();
    let email_scheduled_queue = macro_queues::EmailScheduledQueue::new();
    let sfs_uploader_queue = macro_queues::SfsUploaderQueue::new();
    let link_manager_queue = macro_queues::LinkManagerQueue::new();
    let link_maintenance_queue = macro_queues::LinkMaintenanceQueue::new();
    let sqs_client = sqs_client::SQS::new(macro_aws_config::sqs_client().await)
        .gmail_inbox_sync_queue(&gmail_inbox_sync_queue)
        .gmail_inbox_sync_retry_queue(&gmail_inbox_sync_retry_queue)
        .gmail_ops_queue(&gmail_ops_queue)
        .gmail_label_write_batches(config.gmail_label_write_batches_enabled)
        .email_backfill_queue(&backfill_queue)
        .email_scheduled_queue(&email_scheduled_queue)
        .sfs_uploader_queue(&sfs_uploader_queue)
        .email_link_manager_queue(&link_manager_queue)
        .email_link_maintenance_queue(&link_maintenance_queue);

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

    let gmail_client = gmail_client::GmailClient::new(config.gmail_gcp_queue.as_ref().to_string());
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

    let redis_client = crate::util::redis::RedisClient::new(
        redis_inner_client,
        config.redis_rate_limit_window_secs,
    );

    let sfs_client = StaticFileServiceClient::new(
        config.internal_api_key.to_string(),
        StaticFileServiceUrl::new()?.to_string(),
    );

    let dss_client = DocumentStorageServiceClient::new(
        config.internal_api_key.to_string(),
        DocumentStorageServiceUrl::new()?.to_string(),
    );

    let jwt_args =
        JwtValidationArgs::new_with_secret_manager(config.environment, &secretsmanager_client)
            .await?;
    let event_broker_tracker = TaskTracker::new();
    let macro_event_broker = MacroEventBrokerService::new(
        KafkaEventPublisher::new(config.kafka_brokers.as_ref())
            .context("failed to create kafka event publisher")?,
        macro_event_broker_outbound::spawner::TrackedSpawner::new(event_broker_tracker.clone()),
    );
    let connection_gateway_client = connection_gateway_client::client::ConnectionGatewayClient::new(
        config.internal_api_key.to_string(),
        ConnectionGatewayUrl::new()?.to_string(),
    );
    let flag_settings = crate::outlook_flags::flag_settings(&config)?;
    let service_flags =
        crate::outlook_flags::flag_client(&flag_settings, config.posthog_api_key.as_ref())?;
    let flag_refresh = flag_settings.refresh();
    let contacts_ingress = std::sync::Arc::new(crate::composition::contacts_producer(
        aws_sdk_sqs::Client::new(&aws_config),
        macro_queues::ContactsQueue::new().to_string(),
        Some(service_flags.clone()),
        flag_refresh,
    ));
    let read_receipts = crate::composition::read_receipts(db.clone(), env)?;
    let agent_mailboxes =
        std::sync::Arc::new(crate::composition::agent_mailboxes::agent_mailboxes(
            &config,
            db.clone(),
            Some(service_flags.clone()),
            macro_event_broker.clone(),
        )?);
    let pending_webhook_check =
        crate::composition::agent_mailboxes::ensure_webhook(&config).await?;
    let agent_mail_arrivals =
        std::sync::Arc::new(crate::composition::agent_mailboxes::mail_arrivals(
            &config,
            db.clone(),
            macro_event_broker.clone(),
        )?);
    // The webhook reads the message a notification names once
    // `enable-outlook-notified-message-reads` is on.
    let notified_message_reads = email_core::mailbox::watches::NotifiedMessageReads::default();
    let background_cancellation = tokio_util::sync::CancellationToken::new();
    let background_tracker = TaskTracker::new();
    background_tracker.spawn(crate::db_pool_usage::report(
        db.clone(),
        background_cancellation.clone(),
    ));
    background_tracker.spawn(crate::outlook_flags::run(
        service_flags.clone(),
        crate::outlook_flags::ServiceFlag {
            key: crate::outlook_flags::NOTIFIED_MESSAGE_READS_FLAG,
            context: crate::outlook_flags::OUTLOOK_SYNC_CONTEXT,
            name: "outlook notified message reads",
            set: {
                let switch = notified_message_reads.clone();
                move |on| switch.set(on)
            },
        },
        flag_refresh,
        background_cancellation.clone(),
    ));
    crate::composition::agent_mailboxes::spawn_relay(
        agent_mail_arrivals.clone(),
        agent_mailboxes.clone(),
        &background_tracker,
        background_cancellation.clone(),
    );
    if let Some(check) = pending_webhook_check {
        crate::composition::agent_mailboxes::spawn_webhook_retry(
            check,
            &background_tracker,
            background_cancellation.clone(),
        );
    }
    crate::composition::agent_mailboxes::spawn_reconciler(
        agent_mailboxes.clone(),
        &background_tracker,
        background_cancellation.clone(),
    );
    crate::composition::agent_mailboxes::spawn_walker(
        agent_mailboxes.clone(),
        &background_tracker,
        background_cancellation.clone(),
    );
    let mailbox_action_chunks =
        email_core::models::mailbox_action::MailboxActionChunking::default();
    background_tracker.spawn(feature_flags_core::polling::run(
        service_flags.clone(),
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
        background_cancellation.clone().cancelled_owned(),
    ));
    let imap_engine = crate::composition::imap_engine(
        &config,
        std::sync::Arc::new(crate::outbound::imap_notifier::InProcessImapNotifier::new(
            db.clone(),
        )),
        background_tracker.clone(),
        background_cancellation.clone(),
    )
    .await?;
    let internal_rpc_port = crate::rpc::listen_port(config.environment)?;
    let state = api_context(ApiDependencies {
        flags: service_flags.clone(),
        imap_engine,
        read_receipts,
        agent_mailboxes,
        agent_mail_arrivals,
        config,
        db,
        sqs_client,
        contacts_ingress,
        s3_client,
        gmail_client,
        redis_client,
        auth_service_client,
        sfs_client,
        dss_client,
        connection_gateway_client,
        jwt_args,
        macro_event_broker,
        event_broker_tracker: event_broker_tracker.clone(),
        notified_message_reads,
        mailbox_action_chunks,
    })
    .await?;
    // The internal API other services call over mTLS gRPC.
    let internal_rpc_server = crate::rpc::InternalRpcServer::start(
        &internal_rpc_credentials,
        std::sync::Arc::new(crate::rpc::EmailRpc {
            recent_inbox: state.recent_inbox.clone(),
            draft_replies: state.draft_replies.clone(),
        }),
        state.agent_mailboxes.clone(),
        state.agent_mail_admin.clone(),
        internal_rpc_port,
    )
    .await?;
    // One shutdown signal cancels HTTP, internal RPC, and background workers
    // together so all three drain concurrently inside INTERNAL_RPC_DRAIN_TIMEOUT
    // (100 s), leaving 10 s for the event broker and 10 s of exit headroom
    // inside ECS's 120 s stopTimeout.
    let shutdown = CancellationToken::new();
    let signal_task = tokio::spawn({
        let shutdown = shutdown.clone();
        async move {
            macro_entrypoint::shutdown_signal().await;
            shutdown.cancel();
        }
    });

    let http_drain = async {
        let api = api::setup_and_serve(state, shutdown.clone());
        let mut api = std::pin::pin!(api);
        tokio::select! {
            result = &mut api => {
                // Stop RPC and background workers if HTTP fails or exits early.
                shutdown.cancel();
                result
            }
            () = shutdown.cancelled() => {
                tokio::time::timeout(crate::rpc::INTERNAL_RPC_DRAIN_TIMEOUT, api)
                    .await
                    .context("timed out waiting for the email HTTP listener to finish")?
            }
        }
    };
    let rpc_drain = async {
        shutdown.cancelled().await;
        internal_rpc_server.stop().await;
    };
    let background_drain = async {
        shutdown.cancelled().await;
        background_cancellation.cancel();
        background_tracker.close();
        if tokio::time::timeout(
            crate::rpc::INTERNAL_RPC_DRAIN_TIMEOUT,
            background_tracker.wait(),
        )
        .await
        .is_err()
        {
            tracing::warn!(
                timeout_seconds = crate::rpc::INTERNAL_RPC_DRAIN_TIMEOUT.as_secs(),
                "timed out waiting for background tasks to drain"
            );
        }
    };

    let (api_result, (), ()) = tokio::join!(http_drain, rpc_drain, background_drain);
    signal_task.abort();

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

    api_result
}

/// ECS `stopTimeout` configured in `infra/stacks/email-service/service.ts`.
const ECS_STOP_TIMEOUT: Duration = Duration::from_secs(120);
const EVENT_BROKER_DRAIN_TIMEOUT: Duration = Duration::from_secs(10);
const _: () = assert!(
    crate::rpc::INTERNAL_RPC_MAX_CONNECTION_AGE_GRACE.as_secs()
        < crate::rpc::INTERNAL_RPC_DRAIN_TIMEOUT.as_secs()
        && crate::rpc::INTERNAL_RPC_DRAIN_TIMEOUT.as_secs() + EVENT_BROKER_DRAIN_TIMEOUT.as_secs()
            < ECS_STOP_TIMEOUT.as_secs(),
    "email-service drain timeouts must fit inside ECS stopTimeout with grace < drain"
);
