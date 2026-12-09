#![recursion_limit = "256"]
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use calendar_events_outbound::gateway_refresh::GatewayCalendarRefresh;
use calendar_service::api::context::{ApiContext, AuthorizationService};
use calendar_service::backfill_queue::CalendarBackfillQueueClient;
use calendar_service::calendar_backfill::CalendarBackfillContext;
use calendar_service::calendar_backfill_adapters::RedisCalendarRequestGate;
use calendar_service::calendar_ratelimit::CalendarRateLimiter;
use calendar_service::calendar_reauth::LinkManagerReauthNotifier;
use calendar_service::calendar_tokens::CalendarTokenProviderAdapter;
use calendar_service::config::{Config, calendar_watch_config};
use macro_auth::middleware::decode_jwt::JwtValidationArgs;
use macro_entrypoint::MacroEntrypoint;
use macro_env::Environment;
use service_urls::{
    AppServiceUrl, AuthServiceUrl, ConnectionGatewayUrl, DocumentStorageServiceUrl,
};
use sqlx::postgres::PgPoolOptions;
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use {
    calendar_events_core::mutations::CalendarMutationServiceImpl,
    calendar_events_core::service::CalendarService,
    calendar_events_outbound::google::GoogleCalendarClient,
    calendar_events_outbound::pg::PgCalendarRepository,
};
use {
    macro_authorization_core::models::InternalAuthConfig,
    macro_authorization_inbound::MacroAuthorizationState,
    macro_authorization_outbound::MacroAuthJwtValidator,
    macro_authorization_outbound::PgUserApiKeyAuthorizationRepo,
    macro_authorization_outbound::PgUserApiKeyAuthorizer,
};
use {
    macro_event_broker_core::MacroEventBrokerService,
    macro_event_broker_outbound::kafka_event_publisher::KafkaEventPublisher,
};

const EVENT_BROKER_DRAIN_TIMEOUT: Duration = Duration::from_secs(10);
/// Concurrent Outlook claim loops per task. Each claim takes at most one item
/// per account, as Google's backfill workers take one job per account, and
/// eight cover the measured demand with headroom.
const OUTLOOK_SYNC_LOOPS: usize = 8;
/// How often the Outlook sync logs its queue depth.
const OUTLOOK_QUEUE_DEPTH_INTERVAL: Duration = Duration::from_secs(60);

mod scheduling_recovery;

#[tokio::main]
#[tracing::instrument(err)]
async fn main() -> anyhow::Result<()> {
    MacroEntrypoint::default().init();
    let env = Environment::new_or_prod();

    let aws_config = macro_aws_config::get_macro_aws_config().await;
    let secretsmanager_client = secretsmanager_client::SecretsManager::new(
        aws_sdk_secretsmanager::Client::new(&aws_config),
    );

    let config = Config::from_env().context("expected to be able to generate config")?;
    let serve_internal_rpc = calendar_service::config::should_serve_internal_rpc(
        config.environment,
        config.local_internal_rpc_enabled,
        macro_env_var::optional_read_env_var,
    )?;
    let internal_rpc_config = if serve_internal_rpc {
        let credentials = macro_rpc::tls::InternalRpcCredentials::load()
            .context("could not load calendar service internal RPC credentials")?;
        let port = calendar_service::rpc::listen_port(config.environment)?;
        Some((credentials, port))
    } else {
        None
    };
    let config = config
        .resolve_remote_secrets(env, &secretsmanager_client)
        .await
        .context("expected to be able to resolve config secrets")?;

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

    // One long-lived multiplexed connection shared by the token adapters;
    // cloning it is an Arc bump, not a new TCP dial per provider call.
    let redis_conn = redis_inner_client
        .get_multiplexed_async_connection()
        .await
        .context("failed to get multiplexed redis connection for token sources")?;

    let auth_service_client = authentication_service_client::AuthServiceClient::new(
        config
            .authentication_service_secret_key
            .as_ref()
            .to_string(),
        AuthServiceUrl::new()?.to_string(),
    );

    let connection_gateway_client = connection_gateway_client::client::ConnectionGatewayClient::new(
        config.internal_api_key.to_string(),
        ConnectionGatewayUrl::new()?.to_string(),
    );

    let event_broker_tracker = TaskTracker::new();
    let macro_event_broker = MacroEventBrokerService::new(
        KafkaEventPublisher::new(config.kafka_brokers.as_ref())
            .context("failed to create kafka event publisher")?,
        macro_event_broker_outbound::spawner::TrackedSpawner::new(event_broker_tracker.clone()),
    );

    // Refreshes follow a committed write, so they share the broker's
    // shutdown drain.
    let calendar_refresh = GatewayCalendarRefresh::new(
        connection_gateway_client,
        db.clone(),
        event_broker_tracker.clone(),
    )
    .with_team_refresh(config.calendar_team_sharing_enabled)
    .with_sends(cfg!(feature = "connection_gateway"));

    let worker_cancellation_token = CancellationToken::new();
    let worker_tracker = TaskTracker::new();

    let backfill_queue = macro_queues::CalendarServiceBackfillQueue::new();
    let backfill_queue_client = CalendarBackfillQueueClient::new(
        aws_sdk_sqs::Client::new(&aws_config),
        backfill_queue.to_string(),
    );
    let rate_limiter =
        CalendarRateLimiter::new(redis_inner_client, config.redis_rate_limit_window_secs);

    // Reauth-required notifications ride the shared email link-manager queue,
    // whose email_service consumer owns the single reconnect-your-inbox
    // notification; the queue URL resolves from per-environment defaults.
    let link_manager_queue = macro_queues::LinkManagerQueue::new();
    let reauth_notifier = LinkManagerReauthNotifier::new(
        aws_sdk_sqs::Client::new(&aws_config),
        link_manager_queue.to_string(),
    );

    // Sync scheduler + calendar outbox drain.
    worker_tracker.spawn(calendar_service::calendar_outbox::run(
        db.clone(),
        backfill_queue_client,
        calendar_events_core::service::GoogleCalendarSyncScheduler::new(PgCalendarRepository::new(
            db.clone(),
        )),
        calendar_events_core::changes::CalendarChangeLogRetention::new(PgCalendarRepository::new(
            db.clone(),
        )),
        config.calendar_sync_enabled,
        worker_cancellation_token.clone(),
    ));

    // Calendar backfill queue consumers.
    for _ in 0..config.backfill_queue_workers {
        let worker = sqs_worker::SQSWorker::new(
            aws_sdk_sqs::Client::new(&aws_config),
            backfill_queue.to_string(),
            config.backfill_queue_max_messages,
            config.queue_wait_time_seconds,
        );
        let ctx = CalendarBackfillContext::new(
            db.clone(),
            worker.clone(),
            rate_limiter.clone(),
            redis_conn.clone(),
            auth_service_client.clone(),
            calendar_refresh.clone(),
            macro_event_broker.clone(),
            reauth_notifier.clone(),
            calendar_watch_config(),
            config.calendar_sync_enabled,
        );
        let cancellation_token = worker_cancellation_token.clone();
        worker_tracker.spawn(async move {
            calendar_service::calendar_backfill::run_worker(ctx, worker, cancellation_token).await;
        });
    }
    tracing::info!(
        num_workers = config.backfill_queue_workers,
        "calendar backfill workers started"
    );

    let jwt_args =
        JwtValidationArgs::new_with_secret_manager(config.environment, &secretsmanager_client)
            .await?;
    let authorization_state = MacroAuthorizationState::new(Arc::new(AuthorizationService::new(
        MacroAuthJwtValidator::new(jwt_args.clone()),
        InternalAuthConfig {
            api_key: config.internal_api_key.to_string(),
            default_user_id: None,
        },
        macro_authorization_core::ports::NoBotAuthorizer,
        PgUserApiKeyAuthorizer::new(PgUserApiKeyAuthorizationRepo::new(db.clone())),
    )));

    let calendar_service = Arc::new(
        CalendarService::new(PgCalendarRepository::new(db.clone()))
            .with_team_sharing_enabled(config.calendar_team_sharing_enabled),
    );
    let calendar_team_service = Arc::new(
        calendar_events_core::team::CalendarTeamServiceImpl::with_notifier(
            calendar_events_outbound::pg_team::PgCalendarTeamRepository::new(db.clone()),
            calendar_refresh.clone(),
            config.calendar_team_sharing_enabled,
        ),
    );
    let outlook_provider =
        email_api_client_outbound::OutlookApiClientRepository::with_gate(Arc::new(
            email_api_client_outbound::microsoft_gate::RedisMicrosoftRequestGate::new(
                redis_conn.clone(),
                email_api_client_outbound::microsoft_gate::RequestBudget::Live,
            ),
        ))?
        .with_rejected_token_refresh(Arc::new(CalendarTokenProviderAdapter::new(
            redis_conn.clone(),
            Arc::new(auth_service_client.clone()),
        )));
    let outlook_loops = config.outlook_loops();
    tracing::info!(
        outlook_sync = outlook_loops.sync,
        outlook_projection_relay = outlook_loops.relay,
        "starting the Outlook calendar loops this task runs"
    );
    if outlook_loops.sync {
        let sync = calendar_events_core::outlook::OutlookCalendarSync::new(
            PgCalendarRepository::new(db.clone()),
            outlook_provider.clone(),
            CalendarTokenProviderAdapter::new(
                redis_conn.clone(),
                Arc::new(auth_service_client.clone()),
            ),
            calendar_refresh.clone(),
        )
        .with_writes_enabled(config.outlook_writes_enabled);
        let sync = Arc::new(sync);
        for _ in 0..OUTLOOK_SYNC_LOOPS {
            let sync = Arc::clone(&sync);
            let cancellation = worker_cancellation_token.clone();
            worker_tracker.spawn(async move {
                loop {
                    let result = tokio::select! { _ = cancellation.cancelled() => break, result = sync.run_once() => result };
                    match result { Ok(true) => continue, Ok(false) => {}, Err(error) => tracing::warn!(error=?error, "Outlook calendar synchronization will retry") }
                    tokio::select! { _ = cancellation.cancelled() => break, _ = tokio::time::sleep(Duration::from_secs(2)) => {} }
                }
            });
        }
        let cancellation = worker_cancellation_token.clone();
        worker_tracker.spawn(async move {
            let mut tick = tokio::time::interval(OUTLOOK_QUEUE_DEPTH_INTERVAL);
            loop {
                tokio::select! { _ = cancellation.cancelled() => break, _ = tick.tick() => {} }
                // The report logs its own failure on its span.
                let _ = sync.report_queue_depth().await;
            }
        });
    }
    if outlook_loops.relay {
        let relay = calendar_events_core::outlook::CalendarProjectionRelay::new(
            PgCalendarRepository::new(db.clone()),
            macro_event_broker.clone(),
            calendar_refresh.clone(),
        );
        let cancellation = worker_cancellation_token.clone();
        worker_tracker.spawn(async move {
            loop {
                let result = tokio::select! { _ = cancellation.cancelled() => break, result = relay.run_once() => result };
                match result { Ok(true) => continue, Ok(false) => {}, Err(error) => tracing::warn!(error=?error, "Calendar projection publication will retry") }
                tokio::select! { _ = cancellation.cancelled() => break, _ = tokio::time::sleep(Duration::from_secs(2)) => {} }
            }
        });
    }
    let calendar_mutation_service = Arc::new(
        CalendarMutationServiceImpl::new(
            PgCalendarRepository::new(db.clone()),
            calendar_events_core::providers::CalendarProviders {
                outlook: outlook_provider,
                google: GoogleCalendarClient::with_gate(
                    reqwest::Client::builder()
                        .timeout(Duration::from_secs(30))
                        .build()
                        .context("failed to build the google calendar mutation http client")?,
                    RedisCalendarRequestGate::new(rate_limiter),
                ),
            },
            CalendarTokenProviderAdapter::new(redis_conn, Arc::new(auth_service_client)),
            macro_event_broker.clone(),
            calendar_refresh.clone(),
        )
        .with_outlook_writes_enabled(config.outlook_writes_enabled),
    );

    if config.calendar_sync_enabled && config.outlook_writes_enabled {
        let service = calendar_mutation_service.clone();
        let cancellation = worker_cancellation_token.clone();
        worker_tracker.spawn(async move {
            use calendar_events_core::replacement::CalendarReplacementService;
            loop {
                tokio::select! {
                    _ = cancellation.cancelled() => return,
                    result = service.recover_replacements() => {
                        if let Err(error) = result { tracing::error!(error=?error,"calendar replacement recovery failed"); }
                    }
                }
                tokio::select! {
                    _ = cancellation.cancelled() => return,
                    _ = tokio::time::sleep(Duration::from_secs(15)) => {}
                }
            }
        });
    }

    let meeting_links = Arc::new(
        calendar_scheduling_outbound::meeting_links::HttpMeetingLinks::new(
            DocumentStorageServiceUrl::new()?.as_str(),
            AppServiceUrl::new()?.as_str(),
            config.internal_api_key.to_string(),
        ),
    );
    let scheduling_service = Arc::new(calendar_scheduling_core::service::Service::new(
        calendar_scheduling_outbound::postgres::PostgresRepository::new(db.clone()),
        calendar_scheduling_outbound::macro_services::MacroCalendars::with_meeting_links(
            calendar_service.clone(),
            calendar_mutation_service.clone(),
            meeting_links.clone(),
            match config.environment {
                Environment::Production => Some("https://macro.com".into()),
                Environment::Develop => Some("https://dev.macro.com".into()),
                Environment::Local => None,
            },
        ),
        calendar_scheduling_outbound::macro_services::MacroDirectory(
            teams_outbound::team_repo::TeamRepositoryImpl::new(db.clone()),
        ),
    ));
    if config.calendar_sync_enabled {
        worker_tracker.spawn(scheduling_recovery::run(
            scheduling_service.clone(),
            worker_cancellation_token.clone(),
        ));
    }
    // The internal API other services call over mTLS gRPC.
    let internal_rpc_server = if let Some((credentials, port)) = internal_rpc_config {
        Some(
            calendar_service::rpc::InternalRpcServer::start(
                &credentials,
                config.calendar_sync_enabled,
                calendar_mutation_service.clone(),
                meeting_links.clone(),
                scheduling_service.clone(),
                port,
            )
            .await?,
        )
    } else {
        tracing::info!(
            "internal gRPC API off; set LOCAL_INTERNAL_RPC_ENABLED=true with RPC credentials to serve it"
        );
        None
    };

    let api_context = ApiContext {
        correlation: agent_correlation_inbound::CorrelationState::new(
            agent_correlation_outbound::PgCorrelationRepository(db.clone()),
            jwt_args,
        ),
        config: Arc::new(config),
        authorization_state,
        calendar_service,
        calendar_mutation_service,
        calendar_team_service,
        scheduling_service,
        meeting_links,
    };

    // On a shutdown signal stop worker intake immediately and drain the HTTP
    // API, internal gRPC API, and active workers together under one 25 s
    // budget, leaving 10 s for the event broker drain inside ECS's 40 s stop
    // timeout. If the HTTP API ends on its own, stop the internal API and
    // workers together under the same budget.
    let api = calendar_service::api::setup_and_serve(api_context);
    tokio::pin!(api);
    let api_result = tokio::select! {
        result = &mut api => {
            worker_cancellation_token.cancel();
            worker_tracker.close();
            let drain_deadline =
                tokio::time::Instant::now() + calendar_service::rpc::INTERNAL_RPC_DRAIN_TIMEOUT;
            let stop_rpc = async {
                if let Some(internal_rpc_server) = internal_rpc_server {
                    internal_rpc_server.stop().await;
                }
            };
            tokio::join!(stop_rpc, drain_workers(&worker_tracker, drain_deadline));
            result
        }
        () = macro_entrypoint::shutdown_signal() => {
            worker_cancellation_token.cancel();
            worker_tracker.close();
            let drain_deadline =
                tokio::time::Instant::now() + calendar_service::rpc::INTERNAL_RPC_DRAIN_TIMEOUT;
            let stop_rpc = async {
                if let Some(internal_rpc_server) = internal_rpc_server {
                    internal_rpc_server.stop().await;
                }
            };
            let (result, (), ()) = tokio::join!(
                api,
                stop_rpc,
                drain_workers(&worker_tracker, drain_deadline),
            );
            result
        }
    };

    event_broker_tracker.close();
    tracing::info!("waiting for event broker publishes to drain");
    match tokio::time::timeout(EVENT_BROKER_DRAIN_TIMEOUT, event_broker_tracker.wait()).await {
        Ok(()) => tracing::info!("event broker publishes drained"),
        Err(error) => tracing::warn!(
            error = ?error,
            timeout_seconds = EVENT_BROKER_DRAIN_TIMEOUT.as_secs(),
            "timed out waiting for event broker publishes to drain"
        ),
    }

    api_result
}

async fn drain_workers(worker_tracker: &TaskTracker, deadline: tokio::time::Instant) {
    tracing::info!("waiting for calendar workers to stop");
    match tokio::time::timeout_at(deadline, worker_tracker.wait()).await {
        Ok(()) => tracing::info!("calendar workers stopped"),
        Err(error) => tracing::warn!(
            error = ?error,
            timeout_seconds = calendar_service::rpc::INTERNAL_RPC_DRAIN_TIMEOUT.as_secs(),
            "timed out waiting for calendar workers to stop"
        ),
    }
}
