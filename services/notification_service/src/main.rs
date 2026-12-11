#![recursion_limit = "256"]
use crate::api::context::{ApiContext, AuthorizationService};
use crate::api::user_notification::BLOCKABLE_NOTIFICATIONS;
use ::notification_core::models::email_notification_digest::ports::DigestBatch;
use ::notification_core::service::NotificationEgressService;
use ::notification_inbound::notification_events_listener::NotificationEventsListener;
use ::notification_inbound::worker::NotificationWorker;
use ::notification_outbound::email::{EmailAdapter, SignedUnsubscribeLinks};
use ::notification_outbound::fanout_notification_realtime::FanoutNotificationRealtimePublisher;
use ::notification_outbound::fanout_realtime::FanoutRealtimeSender;
use ::notification_outbound::kafka_notification_realtime::KafkaNotificationRealtimePublisher;
use ::notification_outbound::kafka_realtime::KafkaRealtimeSender;
use ::notification_outbound::mobile::MobilePushAdapter;
use ::notification_outbound::notification_events::PgNotificationEventsReceiver;
use ::notification_outbound::rate_limit::RedisRateLimitAdapter;
use ::notification_outbound::websocket::WebSocketGatewayAdapter;
use ::rate_limit_core::RateLimitServiceImpl;
use anyhow::Context;
use config::Config;
use connection_gateway_client::ConnectionGatewayClient;
use email_formatting::EmailDigestNotification;
use hmac::{Hmac, Mac};
use macro_auth::middleware::decode_jwt::JwtValidationArgs;
use macro_entrypoint::MacroEntrypoint;
use macro_env::Environment;
use secretsmanager_client::SecretManager;
use service_urls::ConnectionGatewayUrl;
use sha2::Sha256;
use sqlx::postgres::PgPoolOptions;
use std::sync::Arc;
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
    macro_event_broker_outbound::spawner::GlobalSpawner,
};

mod api;
mod config;
mod env;
mod model;
mod notification;
mod ping;
mod wiring;

#[tokio::main]
pub async fn main() -> anyhow::Result<()> {
    MacroEntrypoint::default().init();

    // Parse our configuration from the environment.
    let config = Config::from_env().context("expected to be able to generate config")?;

    tracing::trace!("initialized config");

    let (min_connections, max_connections): (u32, u32) = match config.environment {
        Environment::Production => (5, 30),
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

    let aws_config = macro_aws_config::get_macro_aws_config().await;

    let secretsmanager_client = secretsmanager_client::SecretsManager::new(
        aws_sdk_secretsmanager::Client::new(&aws_config),
    );

    let unsubscribe_hmac_secret = secretsmanager_client
        .get_maybe_secret_value(config.environment, config.url_signing_hmac.clone())
        .await?;

    let connection_gateway = ConnectionGatewayClient::new(
        config.internal_api_key.as_ref().to_string(),
        ConnectionGatewayUrl::new()?.to_string(),
    );

    let hmac_key = Hmac::<Sha256>::new_from_slice(unsubscribe_hmac_secret.as_ref().as_bytes())
        .expect("HMAC accepts any key size");

    let redis_client =
        redis::Client::open(config.redis_uri.as_ref()).expect("failed to create redis client");

    #[cfg(feature = "push_notification_event_handler")]
    {
        let event_notif_repo =
            ::notification_outbound::repository::DbNotificationRepository::new(db.clone());
        let event_sns_manager =
            ::notification_outbound::sns_endpoint::SnsEndpointManagerAdapter::new(
                aws_sdk_sns::Client::new(&aws_config),
            );

        let push_event_redis_conn = redis_client
            .get_multiplexed_async_connection()
            .await
            .context("failed to get redis connection for push event digest state machine")?;

        let digest_failure_sm =
            ::notification_core::models::email_notification_digest::StateMachineDriverC {
                message_receipt_repo:
                    ::notification_outbound::message_receipt_repository::DbMessageReceiptRepository::new(
                        db.clone(),
                    ),
                digest_batcher: ::notification_outbound::digest_batcher::RedisDigestBatcher::new(
                    push_event_redis_conn,
                ),
                notif_repo:
                    ::notification_outbound::repository::DbNotificationRepository::new(db.clone()),
                digest_window: std::time::Duration::from_secs(30 * 60),
            };

        let event_service = ::notification_core::service::PushNotificationEventService::new(
            event_notif_repo,
            event_sns_manager,
            digest_failure_sm,
        );
        let event_queue =
            ::notification_outbound::push_notification_event_queue::SqsPushNotificationEventQueue::new(
                aws_sdk_sqs::Client::new(&aws_config),
                macro_queues::PushNotificationEventHandlerQueue::new().to_string(),
                config.notification_queue_max_messages,
                config.notification_queue_wait_time_seconds,
            );
        let event_worker =
            ::notification_inbound::push_notification_event_worker::PushNotificationEventWorker::new(
                event_service,
                event_queue,
            );
        tokio::spawn(async move { event_worker.run().await });
    }

    let sns_client = sns_client::SNS::new(aws_sdk_sns::Client::new(&aws_config));

    let jwt_args =
        JwtValidationArgs::new_with_secret_manager(config.environment, &secretsmanager_client)
            .await?;
    let authorization_state = MacroAuthorizationState::new(Arc::new(AuthorizationService::new(
        MacroAuthJwtValidator::new(jwt_args.clone()),
        InternalAuthConfig {
            api_key: config.internal_api_key.as_ref().to_string(),
            default_user_id: None,
        },
        macro_authorization_core::ports::NoBotAuthorizer,
        PgUserApiKeyAuthorizer::new(PgUserApiKeyAuthorizationRepo::new(db.clone())),
    )));

    let notification_repository =
        ::notification_outbound::repository::DbNotificationRepository::new(db.clone());

    let notification_queue = ::notification_outbound::queue::SqsQueue::new(
        aws_sdk_sqs::Client::new(&aws_config),
        macro_queues::NotificationQueue::new().to_string(),
    );
    let sns_endpoint_manager =
        ::notification_outbound::sns_endpoint::SnsEndpointManagerAdapter::new(
            aws_sdk_sns::Client::new(&aws_config),
        );
    let platform_config = ::notification_core::service::PlatformArnConfig {
        apns_platform_arn: config.sns_apns_platform_arn.as_ref().to_string(),
        fcm_platform_arn: config.sns_fcm_platform_arn.as_ref().to_string(),
        apns_voip_platform_arn: config.sns_apns_voip_platform_arn().to_string(),
    };
    let realtime_event_broker = MacroEventBrokerService::new(
        KafkaEventPublisher::new(config.kafka_brokers.as_ref())
            .context("failed to create Kafka realtime notification publisher")?,
        GlobalSpawner,
    );
    let reader_realtime_adapter = FanoutNotificationRealtimePublisher::new(
        WebSocketGatewayAdapter {
            gateway: connection_gateway.clone(),
        },
        KafkaNotificationRealtimePublisher::new(realtime_event_broker.clone()),
    );
    let notification_events_realtime_adapter = FanoutNotificationRealtimePublisher::new(
        WebSocketGatewayAdapter {
            gateway: connection_gateway.clone(),
        },
        KafkaNotificationRealtimePublisher::new(realtime_event_broker.clone()),
    );
    let notification_events_receiver = PgNotificationEventsReceiver::new(db.clone());
    let mut notification_events_listener = NotificationEventsListener::new(
        notification_events_receiver,
        notification_events_realtime_adapter,
    );
    tokio::spawn(async move {
        tracing::info!("starting notification database event listener");
        notification_events_listener.run().await
    });

    let reader_service = ::notification_core::service::NotificationReaderService {
        repository: notification_repository,
        queue: notification_queue.clone(),
        sns_endpoint: sns_endpoint_manager,
        platform_config,
        realtime: reader_realtime_adapter,
    };
    let ingress_state = ::notification_inbound::http::NotificationRouterState::new(
        reader_service,
        &BLOCKABLE_NOTIFICATIONS,
        hmac_key.clone(),
        authorization_state.clone(),
    );

    // Set up egress worker for delivering notifications from the queue
    let egress_repository =
        ::notification_outbound::repository::DbNotificationRepository::new(db.clone());

    let realtime_adapter = FanoutRealtimeSender::new(
        WebSocketGatewayAdapter {
            gateway: connection_gateway,
        },
        KafkaRealtimeSender::new(realtime_event_broker),
    );

    let mobile_adapter = MobilePushAdapter {
        push_service: aws_sdk_sns::Client::new(&aws_config),
        apns_bundle_id: config.apple_bundle_id.as_ref().to_string(),
        voip_bundle_id: None,
    };

    let ses_client = aws_sdk_sesv2::Client::new(&aws_config);
    let email_adapter = SignedUnsubscribeLinks::new(
        EmailAdapter::new(
            ses_client,
            crate::env::SENDER_ADDRESS.clone(),
            config.ses_configuration_set.value().map(str::to_owned),
        ),
        service_urls::NotificationServiceUrl::new_for_environment(config.environment)?
            .parse_url()?,
        hmac_key.clone(),
    );

    let redis_multiplexed_conn = redis_client
        .get_multiplexed_async_connection()
        .await
        .context("failed to get multiplexed redis connection for egress state machine")?;
    let rate_limit_adapter = RateLimitServiceImpl {
        repo: RedisRateLimitAdapter {
            redis: redis_client,
        },
    };
    let ping_entity_access = entity_access_core::service::EntityAccessServiceImpl::new(
        entity_access_outbound::PgAccessRepository::new(db.clone()),
    );
    // Settings for an agent session are only for sessions the user can see.
    let agent_session_access =
        ping::outbound::entity_access::EntityAccessLinks(ping_entity_access.clone());
    // Pings are flag-gated per sender; one read per send, where a slow
    // answer is better than a refusal.
    let ping_flags = feature_flags_outbound::FeatureFlagsClient::new(
        &feature_flags_outbound::FlagSettings::new(
            config.feature_flags_source,
            config.feature_flags_refresh_secs,
            config.environment,
        )
        .map_err(|error| anyhow::anyhow!("invalid feature flag configuration: {error}"))?,
        config.posthog_api_key.as_ref(),
        std::time::Duration::from_secs(3),
    )
    .map_err(|error| anyhow::anyhow!("invalid feature flag configuration: {error}"))?;
    let ping_state = api::ping::PingState {
        notifications: Arc::new(ping::Pings {
            flags: ping_flags,
            access: ping::outbound::entity_access::EntityAccessLinks(ping_entity_access.clone()),
            feeds: ping::outbound::feed_visibility::FeedCandidateVisibility {
                source: wiring::soup_candidates(db.clone()),
                viewers: attention_feed_inbound::viewers::EntityAccessFeedViewers(Arc::new(
                    ping_entity_access.clone(),
                )),
            },
            messages: ping::outbound::channel_messages::ChannelMessageLinks {
                access: ping_entity_access,
                messages: messages_core::service::MessageService::new(
                    messages_outbound::pg_message_repo::PgMessageRepository::new(db.clone()),
                    messages_core::ports::NoMessageEventPublisher,
                ),
            },
            agents: ping::outbound::bots::BotAgentProfiles(
                bots_outbound::pg_bots_repo::PgBotsRepo::new(db.clone()),
            ),
            allowance: ping::outbound::allowance::HourlyAllowance(rate_limit_adapter.repo.clone()),
            ingress: ::notification_core::service::SqsNotificationIngress {
                queue: ::notification_outbound::queue::SqsQueue::new(
                    aws_sdk_sqs::Client::new(&aws_config),
                    macro_queues::NotificationIngressQueue::new().to_string(),
                ),
            },
        }),
        authorization_state: authorization_state.clone(),
    };

    let egress_state_machine =
        ::notification_core::models::email_notification_digest::StateMachineDriverB {
            message_receipt_repo:
                ::notification_outbound::message_receipt_repository::DbMessageReceiptRepository::new(
                    db.clone(),
                ),
            digest_batcher: ::notification_outbound::digest_batcher::RedisDigestBatcher::new(
                redis_multiplexed_conn.clone(),
            ),
            digest_window: std::time::Duration::from_secs(30 * 60),
        };

    let egress_digest_batcher =
        ::notification_outbound::digest_batcher::RedisDigestBatcher::new(redis_multiplexed_conn);

    let egress_service = NotificationEgressService {
        queue: notification_queue,
        repository: egress_repository,
        realtime: realtime_adapter,
        mobile: mobile_adapter,
        email: email_adapter,
        rate_limiter: rate_limit_adapter,
        state_machine: egress_state_machine,
        digest_batcher: egress_digest_batcher,
    };

    let worker = Arc::new(NotificationWorker::new(egress_service));

    let worker_clone = worker.clone();
    tokio::spawn(async move {
        tracing::info!("starting notification egress worker");
        worker_clone.run_notifications().await
    });

    let env = config.environment;
    let digest_batch_to_email = move |batch: DigestBatch| {
        EmailDigestNotification::new_from_digest_batch(batch, env, hmac_key.clone())
    };

    tokio::spawn(async move {
        tracing::info!("starting digest worker");
        worker.run_digests(digest_batch_to_email).await
    });

    // Set up ingress worker for processing notification requests from the ingress queue.
    // Keep digest/rate-limit Redis usage on REDIS_URI, but read last-online state from the
    // connection-gateway Redis because that is where websocket presence is recorded.
    let ingress_redis_conn = redis::Client::open(config.redis_uri.as_ref())
        .expect("failed to create redis client for ingress")
        .get_multiplexed_async_connection()
        .await
        .context("failed to get redis connection for ingress state machine")?;

    let last_online_redis_conn = redis::Client::open(config.last_online_redis_uri.as_ref())
        .expect("failed to create redis client for last online checker")
        .get_multiplexed_async_connection()
        .await
        .context("failed to get redis connection for last online checker")?;

    let ingress_state_machine =
        ::notification_core::models::email_notification_digest::StateMachineDriverA::new_with_defaults(
            ::notification_outbound::user_existence_checker::DbUserExistenceChecker::new(
                db.clone(),
            ),
            ::notification_outbound::push_notification_checker::PushNotificationCheckerImpl::new(
                ::notification_outbound::repository::DbNotificationRepository::new(db.clone()),
            ),
            ::notification_outbound::last_online_checker::LastOnlineCheckerImpl::new(
                last_online_tracker_core::services::LastOnlineService::new(
                    last_online_tracker_outbound::time::DefaultTime,
                    last_online_tracker_outbound::redis::RedisLastOnlineRepo::new(
                        last_online_redis_conn,
                    ),
                ),
            ),
            ::notification_outbound::digest_batcher::RedisDigestBatcher::new(ingress_redis_conn),
            model_notifications::digest_state::digest_email_block_list(),
        );

    let ingress_repository =
        ::notification_outbound::repository::DbNotificationRepository::new(db.clone());
    let ingress_delivery_queue = ::notification_outbound::queue::SqsQueue::new(
        aws_sdk_sqs::Client::new(&aws_config),
        macro_queues::NotificationQueue::new().to_string(),
    );
    let ingress_service = ::notification_core::service::NotificationIngressService::new(
        ingress_repository,
        ingress_delivery_queue,
        ingress_state_machine,
    )
    .with_channel_sections(
        channel_labels_outbound::section_membership::PgChannelSectionMembership(db.clone()),
    );

    let ingress_queue = ::notification_outbound::queue::SqsQueue::new(
        aws_sdk_sqs::Client::new(&aws_config),
        macro_queues::NotificationIngressQueue::new().to_string(),
    );
    let ingress_worker =
        ::notification_inbound::ingress_worker::IngressWorker::new(ingress_service, ingress_queue);

    tokio::spawn(async move {
        tracing::info!("starting notification ingress worker");
        ingress_worker.run().await
    });

    api::setup_and_serve(
        ApiContext {
            correlation: agent_correlation_inbound::CorrelationState::new(
        agent_correlation_outbound::PgCorrelationRepository(db.clone()), jwt_args),
            item_preferences: ::notification_core::item_preferences::ItemNotificationPreferenceService::new(
                ::notification_outbound::item_preferences::PgItemNotificationPreferenceRepository(db.clone()),
            ),
            channel_settings: ::notification_core::channel_settings::ChannelNotificationSettingsService::new(
                ::notification_outbound::channel_settings::PgChannelNotificationSettingsRepository(db.clone()),
            ),
            section_settings: ::notification_core::section_settings::SectionNotificationSettingsService::new(
                ::notification_outbound::section_settings::PgSectionNotificationSettingsRepository(db.clone()),
            ),
            agent_session_settings: ::notification_core::agent_session_settings::AgentSessionNotificationSettingsService::new(
                ::notification_outbound::agent_session_settings::PgAgentSessionNotificationSettingsRepository(db.clone()),
                agent_session_access,
            ),
            opt_out: ::notification_core::opt_out::OptOutService::new(
                ::notification_outbound::opt_out::PgOptOutRepository(db.clone()),
            ),
            internal_api_key: config.internal_api_key.clone(),
            db,
            sns_client: Arc::new(sns_client),
            config: Arc::new(config),
            authorization_state,
        },
        ingress_state,
        ping_state,
    )
    .await?;

    Ok(())
}
