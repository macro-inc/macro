//! The public event stream service: consumes the public Kafka topics, fans
//! each event out to the live streams (`GET /events/stream`, its
//! `/webhook/events/stream` alias, `/events/catalog`) held open here, and
//! ingests the same events for persisted webhooks and MCP Events
//! subscriptions, which the document storage service delivers from its SQS
//! queue.
//!
//! Clients reach it under the document storage service's `/dss` prefix: the
//! gateway (and the local proxy) route those paths here, and the router is
//! mounted at `/` and `/dss` alike.

// The consumer loops nest the concrete service types past the default query
// depth.
#![recursion_limit = "256"]

mod config;
mod mcp_live_subscribers;
mod outbound;

use anyhow::Context as _;
use axum::Router;
use axum::routing::get;
use config::Config;
use macro_auth::middleware::decode_jwt::JwtValidationArgs;
use macro_entrypoint::{MacroEntrypoint, shutdown_signal};
use macro_env::Environment;
use macro_tower_layers::MacroRequestIdAndTracingLayer;
use sqlx::postgres::PgPoolOptions;
use std::sync::Arc;
use std::time::Duration;
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use tower::ServiceBuilder;
use {
    bots_outbound::pg_bots_repo::PgBotsRepo,
    github_outbound::pg_github_sync_repo::PgGithubSyncRepo,
    github_outbound::pg_installation_claims::PgGithubInstallationClaims,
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

/// PostHog's US origin, used when `POSTHOG_HOST` is unset.
const DEFAULT_POSTHOG_HOST: &str = "https://us.i.posthog.com";
/// Flag reads on the stream path fail closed promptly.
const FLAG_TIMEOUT: Duration = Duration::from_millis(300);
/// Requests slower than this log a warning (a stream's open, not its life).
const SLOW_REQUEST_THRESHOLD: Duration = Duration::from_millis(200);
/// Pause before restarting the live stream consumer after it stopped.
const STREAM_CONSUMER_RESTART_DELAY: Duration = Duration::from_secs(1);
/// Pause before restarting the webhook ingestion consumer after it stopped.
const WEBHOOK_CONSUMER_RESTART_DELAY: Duration = Duration::from_secs(5);
/// The webhook queue adapter's receive settings. This process only sends to
/// the queue (the document storage service receives), so they go unused.
const WEBHOOK_QUEUE_MAX_MESSAGES: i32 = 10;
const WEBHOOK_QUEUE_WAIT_TIME_SECONDS: i32 = 20;
/// How long shutdown waits for the consumers to stop.
const CONSUMER_DRAIN_TIMEOUT: Duration = Duration::from_secs(10);
/// How often shutdown closes the streams admitted since the last close.
const SHUTDOWN_CLOSE_INTERVAL: Duration = Duration::from_millis(250);
/// Request headers the storage service's CORS allows beyond the defaults
/// (Passwords, the CRM access signal, the mail cache profile).
const CORS_REQUEST_HEADERS: [&str; 3] = [
    "x-macro-passwords",
    "x-macro-crm-access-signal",
    "x-macro-mail-cache-profile",
];
/// The CRM access hint header the storage service exposes.
const CRM_ACCESS_HEADER: &str = "x-macro-crm-access";

type EntityAccess = entity_access_core::service::EntityAccessServiceImpl<
    entity_access_outbound::PgAccessRepository,
>;
type Flags = feature_flags_outbound::posthog::PostHogFeatureFlags;
type ContactReads = contacts_core::list_reads::FlaggedContactReads<
    contacts_core::service::ContactsDomainService<
        contacts_outbound::repository::DbContactsRepository,
        Option<contacts_outbound::gateway::ConnectionGatewayNotifier>,
    >,
    contacts_outbound::repository::DbContactsRepository,
    Flags,
>;
type Claims =
    outbound::event_stream::InstallationClaims<PgGithubInstallationClaims, PgGithubSyncRepo>;
type AudienceResolver = event_stream_core::access::AudienceResolver<
    event_stream_outbound::entity_access::EntityAccessDirectory<EntityAccess>,
    event_stream_outbound::pg_teams::PgTeamDirectory,
    outbound::stream_contacts::ContactsStreamChecker<ContactReads>,
    Claims,
>;

#[tokio::main]
async fn main() -> Result<(), rootcause::Report> {
    let entrypoint = MacroEntrypoint::default().init();
    let result = run().await;
    entrypoint.shutdown();
    result.map_err(|error| rootcause::report!("event stream service failed: {error:?}"))
}

async fn run() -> anyhow::Result<()> {
    let config = macro_config::ConfigLoader::load::<Config>()
        .context("failed to load event stream service config")?;

    let (min_connections, max_connections): (u32, u32) = match config.environment {
        Environment::Production => (2, 20),
        Environment::Develop => (1, 10),
        Environment::Local => (1, 5),
    };
    let db = PgPoolOptions::new()
        .min_connections(min_connections)
        .max_connections(max_connections)
        .connect(config.database_url.as_ref())
        .await
        .context("could not connect to db")?;

    let redis_client =
        redis::Client::open(config.redis_uri.as_ref()).context("invalid redis uri")?;

    let aws_config = macro_aws_config::get_macro_aws_config().await;
    let secretsmanager_client = secretsmanager_client::SecretsManager::new(
        aws_sdk_secretsmanager::Client::new(&aws_config),
    );
    let jwt_validation_args =
        JwtValidationArgs::new_with_secret_manager(config.environment, &secretsmanager_client)
            .await?;
    let authorization_state = MacroAuthorizationState::new(Arc::new(
        MacroAuthorizationServiceImpl::new(
            MacroAuthJwtValidator::new(jwt_validation_args.clone()),
            InternalAuthConfig {
                api_key: config.internal_api_key.to_string(),
                default_user_id: None,
            },
            PgBotAuthorizer::new(PgBotAuthorizationRepo::new(db.clone())),
            PgUserApiKeyAuthorizer::new(PgUserApiKeyAuthorizationRepo::new(db.clone())),
        )
        .with_harness_authorizer(PgHarnessAuthorizer::new(
            PgHarnessAuthorizationRepo::new(db.clone()),
        )),
    ));

    let flags = Flags::new(
        config.posthog_host.value().unwrap_or(DEFAULT_POSTHOG_HOST),
        config.posthog_api_key.as_ref().to_owned(),
        FLAG_TIMEOUT,
        config.environment,
    )
    .map_err(|error| anyhow::anyhow!("invalid feature flag configuration: {error}"))?;

    let entity_access = Arc::new(EntityAccess::new(
        entity_access_outbound::PgAccessRepository::new(db.clone()),
    ));
    // A viewer's contact audience follows their `contacts-list-reads` flag,
    // as it does in the contacts service; a failed flag read means the
    // legacy graph.
    let contact_reads = Arc::new(contacts_core::list_reads::FlaggedContactReads::new(
        Arc::new(contacts_core::service::ContactsDomainService {
            repository: contacts_outbound::repository::DbContactsRepository::new(db.clone()),
            notifier: None::<contacts_outbound::gateway::ConnectionGatewayNotifier>,
        }),
        Arc::new(contacts_outbound::repository::DbContactsRepository::new(
            db.clone(),
        )),
        contacts_core::list_reads::ContactListReads::new(flags.clone()),
    ));
    let installation_claims = || {
        outbound::event_stream::InstallationClaims::new(
            PgGithubInstallationClaims::new(db.clone()),
            PgGithubSyncRepo::new(db.clone()),
        )
    };
    let preview_flag =
        || Arc::new(event_stream_outbound::preview_flag::FeatureFlagPreview::new(flags.clone()));

    let cancellation = CancellationToken::new();
    let consumers = TaskTracker::new();

    // Live streams: this process consumes the public topics, keeps the last
    // two minutes for streams that resume (filled from the two minutes
    // before it started), and fans each event out, resolving its audience
    // once for all local streams.
    let feed = Arc::new(event_stream_core::feed::StreamFeed::unfilled(
        event_stream_core::feed::FEED_CAPACITY,
        event_stream_core::feed::FEED_RETENTION,
    ));
    let registry = Arc::new(event_stream_core::registry::Registry::default());
    let audience_resolver: Arc<AudienceResolver> =
        Arc::new(event_stream_core::access::AudienceResolver::new(
            event_stream_outbound::entity_access::EntityAccessDirectory::new(entity_access.clone()),
            event_stream_outbound::pg_teams::PgTeamDirectory::new(db.clone()),
            outbound::stream_contacts::ContactsStreamChecker::new(contact_reads),
            installation_claims(),
            Arc::new(event_stream_core::access::AccessCaches::default()),
        ));
    let stream_service = event_stream_core::stream::StreamService::new(
        registry.clone(),
        audience_resolver.clone(),
        feed.clone(),
        preview_flag(),
        Arc::new(
            event_stream_outbound::stream_limiter::LeaseStreamLimiter::new(
                rate_limit_outbound::redis_concurrency::RedisConcurrencyLimitAdapter {
                    redis: redis_client,
                },
            ),
        ),
    )
    .with_team_agents(Arc::new(
        outbound::stream_team_agents::TeamAgentStreamChecker::new(
            team_agents_outbound::pg_team_agents_repo::PgTeamAgentsRepo::new(db.clone()),
        ),
    ));
    let stream_state = event_stream_inbound::stream_router::EventStreamRouterState::new(
        stream_service,
        outbound::event_stream::RepoBotOwners::new(Arc::new(PgBotsRepo::new(db.clone()))),
        authorization_state,
    );

    // The email family streams live only once its default-off flag is on.
    let switches = Arc::new(event_stream_core::switches::StreamSwitches::default());
    consumers.spawn(feature_flags_core::polling::run(
        Some(flags.clone()),
        feature_flags_core::polling::DefaultOffFlag {
            key: event_stream_core::switches::PUBLIC_EVENT_STREAM_EMAIL_FLAG,
            name: "live email event streams",
            context: feature_flags_core::ServiceContext::new(
                event_stream_core::switches::STREAM_SWITCHES_CONTEXT,
            ),
            set: {
                let switches = switches.clone();
                move |enabled| switches.set_email(enabled)
            },
        },
        cancellation.clone().cancelled_owned(),
    ));
    consumers.spawn(run_live_stream_consumer(
        config.kafka_brokers.as_ref().to_owned(),
        event_stream_core::fan_out::FanOut::new(registry.clone(), audience_resolver, feed),
        switches,
        cancellation.clone(),
    ));

    // Webhook ingestion: decides which persisted webhooks and MCP Events
    // subscriptions each public event reaches and queues the deliveries for
    // the document storage service.
    let webhook_repository = webhook_outbound::PgRepository::new(db.clone());
    let webhook_queue = webhook_outbound::SqsWebhookQueue::new(
        Arc::new(sqs_client::SQS::new(aws_sdk_sqs::Client::new(&aws_config))),
        macro_queues::WebhookEventQueue::new().to_string(),
        WEBHOOK_QUEUE_MAX_MESSAGES,
        WEBHOOK_QUEUE_WAIT_TIME_SECONDS,
    );
    let mcp_subscription_repository =
        webhook_outbound::PgMcpSubscriptionRepository::new(db.clone());
    let mcp_live_subscribers = webhook_core::mcp::live_subscribers::McpLiveSubscribers::default();
    consumers.spawn(mcp_live_subscribers::run(
        mcp_live_subscribers.clone(),
        mcp_subscription_repository.clone(),
        cancellation.clone(),
    ));
    let webhook_ingestion = webhook_core::ingestion::WebhookEventIngestionServiceImpl::new(
        entity_access,
        webhook_repository.clone(),
        webhook_queue.clone(),
    )
    .with_interest(Arc::new(webhook_core::interest::CachedInterest::new(
        webhook_repository,
    )))
    .with_preview_flag(preview_flag())
    .with_audience_directories(
        Arc::new(event_stream_outbound::pg_teams::PgTeamDirectory::new(
            db.clone(),
        )),
        Arc::new(installation_claims()),
    )
    .with_mcp_fanout(webhook_core::mcp::service::McpEventFanoutImpl::new(
        mcp_subscription_repository,
        webhook_queue,
        mcp_live_subscribers,
    ));
    consumers.spawn(run_webhook_ingestion_consumer(
        config.kafka_brokers.as_ref().to_owned(),
        webhook_ingestion,
        cancellation.clone(),
    ));

    let routes =
        event_stream_inbound::stream_router::event_stream_router::<_, _, _, ()>(stream_state);
    let app = Router::new()
        .merge(routes.clone())
        .nest("/dss", routes)
        .layer(axum::middleware::from_fn_with_state(
            agent_correlation_inbound::CorrelationState::new(
                agent_correlation_outbound::PgCorrelationRepository(db.clone()),
                jwt_validation_args,
            ),
            agent_correlation_inbound::propagate,
        ))
        .layer(
            ServiceBuilder::new()
                .layer(MacroRequestIdAndTracingLayer::new(SLOW_REQUEST_THRESHOLD).into_inner())
                // The storage service's CORS, whose paths these are: browser
                // callers send its headers to every `/dss` route.
                .layer(
                    macro_cors::cors_layer_with_headers(
                        CORS_REQUEST_HEADERS
                            .iter()
                            .map(|name| axum::http::HeaderName::from_static(name))
                            .collect(),
                    )
                    .expose_headers([
                        axum::http::header::RETRY_AFTER,
                        axum::http::HeaderName::from_static(CRM_ACCESS_HEADER),
                    ]),
                ),
        )
        // Health checks stay out of the request logs.
        .route("/health", get(health));

    let listener = tokio::net::TcpListener::bind(("0.0.0.0", config.port))
        .await
        .context("failed to bind the HTTP listener")?;
    tracing::info!(
        port = config.port,
        environment = ?config.environment,
        "event stream service listening"
    );
    // Open streams end only when they are closed, so shutdown stops the
    // consumers and closes every stream, again until the server has drained
    // (a stream still being admitted registers after the first close).
    let drained = CancellationToken::new();
    let served = axum::serve(listener, app.into_make_service())
        .with_graceful_shutdown({
            let cancellation = cancellation.clone();
            let drained = drained.clone();
            async move {
                shutdown_signal().await;
                tracing::info!("shutting down: closing live streams");
                cancellation.cancel();
                tokio::spawn(async move {
                    loop {
                        registry.close_all(event_stream_core::models::CloseReason::Shutdown);
                        tokio::select! {
                            _ = drained.cancelled() => break,
                            _ = tokio::time::sleep(SHUTDOWN_CLOSE_INTERVAL) => {}
                        }
                    }
                });
            }
        })
        .await
        .context("http server failed");
    drained.cancel();

    cancellation.cancel();
    consumers.close();
    if tokio::time::timeout(CONSUMER_DRAIN_TIMEOUT, consumers.wait())
        .await
        .is_err()
    {
        tracing::warn!(
            timeout_seconds = CONSUMER_DRAIN_TIMEOUT.as_secs(),
            "timed out waiting for the event consumers to stop"
        );
    }
    served
}

/// Answer the load balancer's and compose's health checks.
async fn health() -> &'static str {
    "healthy"
}

/// Run the ungrouped live-stream consumer until `cancellation`, restarting it
/// when it stops. Every task runs one, so each holds every public event.
async fn run_live_stream_consumer<A, T, C, G>(
    brokers: String,
    fan_out: event_stream_core::fan_out::FanOut<A, T, C, G>,
    switches: Arc<event_stream_core::switches::StreamSwitches>,
    cancellation: CancellationToken,
) where
    A: event_stream_core::ports::AccessDirectory,
    T: event_stream_core::ports::TeamDirectory,
    C: event_stream_core::ports::ContactDirectory,
    G: event_stream_core::ports::GithubClaims,
{
    // Carried across restarts: a restart resumes where the last run left off.
    let mut state = event_stream_inbound::stream_consumer::StreamConsumerState::default();
    loop {
        let result = event_stream_inbound::stream_consumer::run_stream_consumer(
            &brokers,
            &fan_out,
            &switches,
            &mut state,
            cancellation.cancelled(),
        )
        .await;
        if cancellation.is_cancelled() {
            break;
        }
        if let Err(error) = result {
            tracing::error!(error = ?error, "live event stream consumer stopped");
        }
        tokio::select! {
            biased;
            _ = cancellation.cancelled() => {
                fan_out.close_all(event_stream_core::models::CloseReason::Shutdown);
                break;
            }
            _ = tokio::time::sleep(STREAM_CONSUMER_RESTART_DELAY) => {}
        }
    }
}

/// Run the webhook ingestion consumer group until `cancellation`, restarting
/// it when it stops.
async fn run_webhook_ingestion_consumer<S>(
    brokers: String,
    service: S,
    cancellation: CancellationToken,
) where
    S: webhook_core::ingestion::WebhookEventIngestionService + Clone,
{
    loop {
        if cancellation.is_cancelled() {
            break;
        }
        tracing::info!("starting webhook event consumer");
        let result = webhook_inbound::kafka_consumer::run_webhook_event_consumer(
            &brokers,
            service.clone(),
            cancellation.cancelled(),
        )
        .await;
        if cancellation.is_cancelled() {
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
            _ = cancellation.cancelled() => break,
            _ = tokio::time::sleep(WEBHOOK_CONSUMER_RESTART_DELAY) => {}
        }
    }
}
