#![recursion_limit = "256"]
use std::{sync::Arc, time::Duration};

#[cfg(feature = "processing")]
use crate::inbound::kafka_consumer::{
    EmailLaneEvent, IndexMetrics, KafkaProcessingContext, Lane, LeaveTogether, LiveLaneEvent,
    publish_lane_backlog, run_event_consumer,
};
use crate::{
    api::context::{ApiContext, AuthorizationService},
    config::DatabaseUrlReadonly,
    domain::{
        backfill_gate::{
            BackfillGate, PAUSE_POLL_INTERVAL, PAUSE_READ_TIMEOUT, read_pause, watch_pause,
        },
        jobs::BackfillJobs,
        service::BackfillOrchestrator,
    },
    outbound::{
        backfill_control::DynamoBackfillControl,
        property_search_indexer::DirectPropertyBackfillIndexer, publisher::SqsSearchEventPublisher,
        source::PgBackfillSource,
    },
    process::{context::SearchProcessingContext, worker::run_search_processing_workers},
};
use anyhow::Context;
use config::{Config, Environment};
use lexical_client::LexicalClient;
use macro_entrypoint::MacroEntrypoint;
use opensearch_client::OpensearchClient;
#[cfg(all(feature = "pdf", not(feature = "no_pdf")))]
use rust_embed::RustEmbed;
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
#[cfg(feature = "processing")]
use tokio_retry::{Retry, strategy::FixedInterval};
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use {
    macro_authorization_core::models::InternalAuthConfig,
    macro_authorization_inbound::MacroAuthorizationState,
    macro_authorization_outbound::NoopMacroAuthJwtValidator,
    macro_authorization_outbound::PgUserApiKeyAuthorizationRepo,
    macro_authorization_outbound::PgUserApiKeyAuthorizer,
};
use {
    macro_event_broker_core::MacroEventBrokerService,
    macro_event_broker_outbound::kafka_event_publisher::KafkaEventPublisher,
};

mod api;
mod config;
mod domain;
#[cfg(feature = "processing")]
#[allow(dead_code)] // Wired into service startup with the Kafka configuration.
mod inbound;
mod outbound;
mod parsers;
mod process;

/// Concrete [`BackfillOrchestrator`] wired to the production Postgres source,
/// SQS publisher, and direct property indexer. Lives in the wiring module so
/// the domain stays agnostic of which adapters back it.
pub type BackfillServiceImpl =
    BackfillOrchestrator<PgBackfillSource, SqsSearchEventPublisher, DirectPropertyBackfillIndexer>;

/// Production wiring for the authoritative agent-session search projection.
pub type AgentSessionIndexer = domain::agent_session_index::AgentSessionIndexService<
    agent_session_core::search::indexing::SearchSnapshotServiceImpl<
        agent_session_outbound::postgres::search::PgSearchIndexingRepo,
        agent_fold_core::service::FoldedMessageService<
            agent_session_outbound::postgres::PgAgentSessionRepo<
                bots_outbound::pg_bots_repo::PgBotsRepo,
            >,
        >,
    >,
    outbound::agent_session_search::OpenSearchAgentSessionIndex,
>;

/// Production wiring for fenced email search indexing.
pub type EmailIndexer = domain::email_index::EmailIndexService<
    outbound::email_index_source::PgEmailIndexSource,
    outbound::email_thread_leases::PgEmailThreadLeases,
    outbound::email_search::OpenSearchEmailIndex,
>;

/// Production wiring for the email attachment status backfill.
pub type EmailAttachmentStatusBackfill =
    domain::email_attachment_status::EmailAttachmentStatusBackfill<
        outbound::document_email::PgLinkedDocuments,
        outbound::email_attachment_search::OpenSearchEmailAttachmentFlags,
    >;

/// Production wiring for the deleted chat message repair.
pub type DeletedChatMessageRepair = domain::chat_message_repair::DeletedChatMessageRepair<
    outbound::chat_message_repair::OpenSearchChatMessages,
    outbound::chat_message_repair::PgChatRows,
>;

/// Production wiring for the deleted calendar event repair.
pub type DeletedCalendarEventRepair = domain::calendar_event_repair::DeletedCalendarEventRepair<
    outbound::calendar_event_repair::OpenSearchCalendarEvents,
    outbound::calendar_event_repair::PgCalendarEventRows,
>;

/// Production wiring for the missing document repair.
pub type MissingDocumentRepair = domain::missing_document_repair::MissingDocumentRepair<
    outbound::missing_document_repair::PgLiveDocuments,
    outbound::missing_document_repair::OpenSearchDocumentIndex,
    outbound::missing_document_repair::SqsFullIndexQueue,
>;

/// Resolve a read-replica macrodb URL and
/// connect a small pool. Returns `None` when the replica URL is missing,
/// blank. Failures
/// are intentionally warning-level rather than fatal: the readonly pool is a
/// contention optimisation, not a correctness requirement (e.g. local laptop
/// dev cannot reach the VPC-gated read replica).
async fn resolve_readonly_pool(read_only_db_url: DatabaseUrlReadonly) -> Option<PgPool> {
    if let Some(url) = read_only_db_url.value() {
        match PgPoolOptions::new()
            .min_connections(1)
            .max_connections(10)
            .connect(url)
            .await
        {
            Ok(pool) => Some(pool),
            Err(e) => {
                tracing::warn!(error=?e, "could not connect to readonly macrodb; backfills will use primary");
                None
            }
        }
    } else {
        None
    }
}

#[cfg(all(feature = "pdf", not(feature = "no_pdf")))]
#[allow(dead_code)]
#[derive(RustEmbed)]
#[folder = "pdfium-lib/linux/"]
struct PdfiumLib;

#[cfg(feature = "processing")]
const CONSUMER_RESTART_DELAY: Duration = Duration::from_secs(5);
const EVENT_BROKER_DRAIN_TIMEOUT: Duration = Duration::from_secs(10);
/// Upper bound on Tokio runtime teardown after workers, consumers, publishes,
/// and telemetry have already drained, so an abandoned blocking parse
/// (PDF/design) cannot delay process exit past ECS's `stopTimeout`.
pub(crate) const RUNTIME_SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(1);

#[cfg(feature = "processing")]
async fn supervise_event_consumer<L: Lane>(
    brokers: String,
    context: KafkaProcessingContext,
    leave: LeaveTogether,
    shutdown_token: CancellationToken,
) {
    let _ = Retry::start(FixedInterval::new(CONSUMER_RESTART_DELAY), || {
        let consumer_brokers = brokers.clone();
        let consumer_context = context.clone();
        let consumer_leave = leave.clone();
        let consumer_shutdown_token = shutdown_token.clone();

        async move {
            if consumer_shutdown_token.is_cancelled() {
                return Ok(());
            }

            let task_shutdown_token = consumer_shutdown_token.clone();
            let consumer_result = tokio::spawn(async move {
                run_event_consumer::<L>(
                    &consumer_brokers,
                    consumer_context,
                    consumer_leave,
                    task_shutdown_token.cancelled_owned(),
                )
                .await
            })
            .await;

            if consumer_shutdown_token.is_cancelled() {
                tracing::info!(lane = L::NAME, "search processing event consumer stopped after shutdown");
                return Ok(());
            }

            match consumer_result {
                Ok(Ok(())) => {
                    tracing::error!(lane = L::NAME, "search processing event consumer exited unexpectedly");
                }
                Ok(Err(error)) => {
                    tracing::error!(lane = L::NAME, error = ?error, "search processing event consumer failed");
                }
                Err(error) if error.is_panic() => {
                    tracing::error!(lane = L::NAME, error = ?error, "search processing event consumer panicked");
                }
                Err(error) => {
                    tracing::error!(lane = L::NAME, error = ?error, "search processing event consumer task was cancelled");
                }
            }

            tracing::warn!(
                lane = L::NAME,
                restart_delay_seconds = CONSUMER_RESTART_DELAY.as_secs(),
                "search processing event consumer stopped; waiting before restart"
            );
            Err(())
        }
    })
    .await;

    tracing::info!(
        lane = L::NAME,
        "search processing event consumer supervisor stopped"
    );
}

fn main() -> anyhow::Result<()> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .context("building tokio runtime")?;
    let result = runtime.block_on(run());
    runtime.shutdown_timeout(RUNTIME_SHUTDOWN_TIMEOUT);
    result
}

async fn run() -> anyhow::Result<()> {
    let telemetry = MacroEntrypoint::default().init();

    // Parse our configuration from the environment.
    let config = Config::from_env().context("expected to be able to generate config")?;
    tracing::trace!("initialized config");

    let (min_connections, max_connections): (u32, u32) = match config.environment {
        Environment::Production => (5, 50),
        Environment::Develop => (1, 25),
        Environment::Local => (1, 10),
    };

    let db = PgPoolOptions::new()
        .min_connections(min_connections)
        .max_connections(max_connections)
        .connect(config.database_url.as_ref())
        .await
        .context("could not connect to db")?;

    tracing::trace!(
        min_connections,
        max_connections,
        "initialized db connection"
    );

    let authorization_state = MacroAuthorizationState::new(Arc::new(AuthorizationService::new(
        NoopMacroAuthJwtValidator, // we only have internal calls in this service.
        InternalAuthConfig {
            api_key: config.internal_api_key.to_string(),
            default_user_id: None,
        },
        macro_authorization_core::ports::NoBotAuthorizer,
        PgUserApiKeyAuthorizer::new(PgUserApiKeyAuthorizationRepo::new(db.clone())),
    )));

    let aws_config = macro_aws_config::get_macro_aws_config().await;
    let search_event_queue = macro_queues::SearchEventQueue::new();
    let raw_sqs_client = aws_sdk_sqs::Client::new(&aws_config);
    let sqs_client =
        sqs_client::SQS::new(raw_sqs_client.clone()).search_event_queue(&search_event_queue);

    let s3_client = Arc::new(s3_client::S3::new(macro_aws_config::s3_client().await));

    let opensearch_client = Arc::new(
        OpensearchClient::new(
            config.opensearch_url.to_string(),
            config.opensearch_username.to_string(),
            config.opensearch_password.as_ref().to_string(),
        )
        .context("unable to create opensearch client")?,
    );

    if let Err(e) = opensearch_client.health().await {
        tracing::error!(error=?e, "error connecting to opensearch");
        return Err(e);
    }

    // Global backfills use the replica when available. Explicit channel scopes
    // and queue workers use the primary so replica lag cannot hide imports.
    let backfill_db = match resolve_readonly_pool(config.database_url_readonly.clone()).await {
        Some(pool) => {
            tracing::info!("using read-replica pool for backfill reads");
            pool
        }
        None => {
            tracing::info!("backfills will read from the primary pool");
            db.clone()
        }
    };

    let sqs_client = Arc::new(sqs_client);

    let session_repo = agent_session_outbound::postgres::PgAgentSessionRepo::new(
        db.clone(),
        entity_registry_db_utils::OwnedEntityRegistrar::new(
            entity_registry_core::OwnerGrantPolicy::new(
                bots_outbound::pg_bots_repo::PgBotsRepo::new(db.clone()),
            ),
        ),
    );
    // Waiting advisory locks must not exhaust the pool used to read ACP logs.
    let session_lock_pool = PgPoolOptions::new()
        .max_connections(10)
        .connect_lazy(config.database_url.as_ref())?;
    let agent_session_indexer = Arc::new(AgentSessionIndexer::new(
        agent_session_core::search::indexing::SearchSnapshotServiceImpl::new(
            agent_session_outbound::postgres::search::PgSearchIndexingRepo::new(
                db.clone(),
                session_lock_pool,
            ),
            agent_fold_core::service::FoldedMessageService::new(session_repo),
        ),
        outbound::agent_session_search::OpenSearchAgentSessionIndex(opensearch_client.clone()),
    ));

    // Every email writer leases its threads on the primary and reads the
    // primary, so its version covers every change committed before it.
    let email_indexer = Arc::new(EmailIndexer::new(
        outbound::email_index_source::PgEmailIndexSource::new(db.clone()),
        outbound::email_thread_leases::PgEmailThreadLeases::new(
            <sqlx::postgres::PgConnectOptions as std::str::FromStr>::from_str(
                config.database_url.as_ref(),
            )?,
            config.backfill_max_in_flight,
        ),
        outbound::email_search::OpenSearchEmailIndex::new(opensearch_client.clone()),
    ));

    let dynamodb_client = aws_sdk_dynamodb::Client::new(&aws_config);
    let backfill_control = DynamoBackfillControl::new(
        dynamodb_client.clone(),
        config.backfill_jobs_table.to_string(),
    );
    // A task that starts while backfills are paused must not admit any first.
    let paused_at_start = read_pause(&backfill_control, PAUSE_READ_TIMEOUT).await;
    let (backfill_pause, backfill_paused) = tokio::sync::watch::channel(paused_at_start);
    let backfill_gate = BackfillGate::new(config.backfill_max_in_flight, backfill_paused);

    let email_attachment_status_backfill = Arc::new(EmailAttachmentStatusBackfill::new(
        // The primary, not the backfill replica: a lagging replica can still
        // show a link a release already removed, and the backfill would then
        // write `true` after the release consumer wrote `false`.
        outbound::document_email::PgLinkedDocuments::new(db.clone()),
        outbound::email_attachment_search::OpenSearchEmailAttachmentFlags(
            opensearch_client.clone(),
        ),
        backfill_gate.clone(),
    ));

    let deleted_chat_message_repair = Arc::new(DeletedChatMessageRepair::new(
        outbound::chat_message_repair::OpenSearchChatMessages(opensearch_client.clone()),
        outbound::chat_message_repair::PgChatRows::new(backfill_db.clone()),
        outbound::chat_message_repair::PgChatRows::new(db.clone()),
        backfill_gate.clone(),
    ));

    let deleted_calendar_event_repair = Arc::new(DeletedCalendarEventRepair::new(
        outbound::calendar_event_repair::OpenSearchCalendarEvents(opensearch_client.clone()),
        outbound::calendar_event_repair::PgCalendarEventRows::new(backfill_db.clone()),
        outbound::calendar_event_repair::PgCalendarEventRows::new(db.clone()),
        backfill_gate.clone(),
    ));

    let missing_document_repair = Arc::new(MissingDocumentRepair::new(
        outbound::missing_document_repair::PgLiveDocuments::new(backfill_db.clone()),
        outbound::missing_document_repair::OpenSearchDocumentIndex(opensearch_client.clone()),
        outbound::missing_document_repair::SqsFullIndexQueue::new(
            backfill_db.clone(),
            sqs_client.clone(),
        ),
        backfill_gate.clone(),
    ));

    let backfill_service = Arc::new(BackfillOrchestrator::new(
        PgBackfillSource::new(backfill_db, db.clone(), config.backfill_page_sizes()?),
        SqsSearchEventPublisher::new(sqs_client.clone()),
        DirectPropertyBackfillIndexer::new(
            db.clone(),
            opensearch_client.clone(),
            email_indexer.clone(),
        ),
        backfill_gate.clone(),
    ));

    let shutdown_token = CancellationToken::new();
    let backfill_pause_tracker = TaskTracker::new();
    backfill_pause_tracker.spawn(watch_pause(
        backfill_control.clone(),
        backfill_pause,
        PAUSE_POLL_INTERVAL,
        shutdown_token.clone(),
    ));
    backfill_pause_tracker.close();
    let event_broker_tracker = TaskTracker::new();
    #[cfg(feature = "processing")]
    let mailbox_delete_tracker = TaskTracker::new();
    #[cfg(feature = "processing")]
    let backlog_tracker = TaskTracker::new();
    let macro_event_broker = MacroEventBrokerService::new(
        KafkaEventPublisher::new(config.kafka_brokers.as_ref())
            .context("failed to create kafka event publisher")?,
        macro_event_broker_outbound::spawner::TrackedSpawner::new(event_broker_tracker.clone()),
    );

    #[cfg(feature = "processing")]
    let queue_workers = TaskTracker::new();
    #[cfg(feature = "processing")]
    let consumer_supervisor = {
        // Ensures that pdfium binary exists so we can kill the container early on failure
        #[cfg(all(feature = "pdf", not(feature = "no_pdf")))]
        if !std::fs::exists("./pdfium-lib/linux/libpdfium.so").expect("able to find file") {
            anyhow::bail!("libpdfium.so is missing");
        } else {
            tracing::trace!("libpdfium is present");
        }

        let lexical_client = Arc::new(LexicalClient::new(
            config.internal_api_key.to_string(),
            config.lexical_service_url.clone(),
        ));

        let live_word = Arc::new(outbound::live_word::LiveWordReader::new(
            service_urls::DocumentStorageServiceUrl::new()?.to_string(),
            config.internal_api_key.to_string(),
        )?);

        let search_event_queue_url = search_event_queue.to_string();
        let worker = sqs_worker::SQSWorker::new(
            raw_sqs_client.clone(),
            search_event_queue_url.clone(),
            config.queue_max_messages,
            config.queue_wait_time_seconds,
        );
        let index_metrics = IndexMetrics::global();

        let kafka_processing_context = KafkaProcessingContext {
            agent_session_indexer: agent_session_indexer.clone(),
            email_indexer: email_indexer.clone(),
            db: db.clone(),
            opensearch_client: opensearch_client.clone(),
            s3_client: s3_client.clone(),
            document_storage_bucket: config.document_storage_bucket.to_string(),
            lexical_client: lexical_client.clone(),
            live_word: live_word.clone(),
            calendar_search_enabled: config.calendar_search_enabled,
            mailbox_deletes: process::email::mailbox_delete::MailboxDeletes::new(
                opensearch_client.clone(),
                mailbox_delete_tracker.clone(),
                shutdown_token.clone(),
            ),
            calendar_link_deletes: process::email::mailbox_delete::MailboxDeletes::new(
                Arc::new(
                    process::calendar_event::link_delete::CalendarLinkDeleteTasks::new(
                        opensearch_client.clone(),
                        db.clone(),
                    ),
                ),
                mailbox_delete_tracker.clone(),
                shutdown_token.clone(),
            ),
            metrics: index_metrics.clone(),
            replays: sqs_client.clone(),
            full_index: Arc::new(outbound::missing_document_repair::SqsFullIndexQueue::new(
                db.clone(),
                sqs_client.clone(),
            )),
        };
        let search_processing_context = SearchProcessingContext {
            db: db.clone(),
            email_indexer: email_indexer.clone(),
            worker: Arc::new(worker.clone()),
            sqs_client: raw_sqs_client,
            search_event_queue_url,
            document_storage_bucket: config.document_storage_bucket.to_string(),
            s3_client: s3_client.clone(),
            opensearch_client: opensearch_client.clone(),
            lexical_client,
            live_word,
            calendar_search_enabled: config.calendar_search_enabled,
            broker_events: kafka_processing_context.clone(),
            backfill_gate: backfill_gate.clone(),
            messages_per_receive: u32::try_from(config.queue_max_messages).unwrap_or(1),
        };
        run_search_processing_workers(
            search_processing_context,
            config.worker_count,
            shutdown_token.clone(),
            &queue_workers,
        );
        queue_workers.close();
        backlog_tracker.spawn(publish_lane_backlog(
            index_metrics,
            outbound::cloudwatch_backlog::CloudWatchBacklog::new(
                config.environment,
                aws_sdk_cloudwatch::Client::new(&aws_config),
            ),
            shutdown_token.clone(),
        ));
        let brokers = config.kafka_brokers.as_ref().to_owned();
        let leave = LeaveTogether::new(2);
        let email = tokio::spawn(supervise_event_consumer::<EmailLaneEvent>(
            brokers.clone(),
            kafka_processing_context.clone(),
            leave.clone(),
            shutdown_token.clone(),
        ));
        let live = tokio::spawn(supervise_event_consumer::<LiveLaneEvent>(
            brokers,
            kafka_processing_context,
            leave,
            shutdown_token.clone(),
        ));
        async move {
            let (email, live) = tokio::join!(email, live);
            email.and(live)
        }
    };

    let backfill_jobs = BackfillJobs::new(
        dynamodb_client,
        config.backfill_jobs_table.to_string(),
        std::time::Duration::from_secs(config.backfill_job_ttl_seconds()?),
    );
    if matches!(config.environment, Environment::Local) {
        backfill_jobs
            .ensure_table()
            .await
            .context("failed to ensure backfill jobs table exists")?;
    }

    let api_result = api::setup_and_serve(
        ApiContext {
            agent_session_indexer,
            db,
            authorization_state,
            opensearch_client,
            config: Arc::new(config),
            backfill_service,
            backfill_jobs,
            email_attachment_status_backfill,
            deleted_chat_message_repair,
            deleted_calendar_event_repair,
            missing_document_repair,
            macro_event_broker,
            backfill_control,
            backfill_gate,
        },
        shutdown_token.clone(),
    )
    .await;

    shutdown_token.cancel();
    backfill_pause_tracker.wait().await;
    // The queue workers drain beside the Kafka consumer, inside the task's
    // stop timeout.
    #[cfg(feature = "processing")]
    let (consumer_result, ()) = tokio::join!(consumer_supervisor, queue_workers.wait());
    #[cfg(feature = "processing")]
    let consumer_result =
        consumer_result.context("search processing event consumer supervisor failed");
    if let Err(error) = telemetry.force_flush().await {
        tracing::warn!(error = ?error, "could not flush telemetry after the consumer stopped");
    }

    // Followers stop at the cancelled token; OpenSearch finishes their tasks.
    #[cfg(feature = "processing")]
    {
        mailbox_delete_tracker.close();
        mailbox_delete_tracker.wait().await;
        backlog_tracker.close();
        backlog_tracker.wait().await;
    }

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

    #[cfg(feature = "processing")]
    let result = consumer_result.and(api_result);
    #[cfg(not(feature = "processing"))]
    let result = api_result;
    telemetry.shutdown();
    result
}
