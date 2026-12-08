//! The service's composition root: reads config and wires every adapter and
//! domain service into the HTTP server.

use analytics_client::{
    AnalyticsClient, AnalyticsClientConfig, GoogleAnalyticsConfig, MetaConfig, PostHogConfig,
};
use anyhow::{Context, anyhow};
use bots_outbound::pg_bots_repo::PgBotsRepo;
use channels_outbound::{
    connection_gateway_realtime::ConnectionGatewayChannelRealtimePublisher,
    contacts_dispatcher::ContactsChannelDispatcher, notification_sender::NotificationChannelSender,
    pg_channel_reference_share_permissions::PgChannelReferenceSharePermissions,
    pg_channels_repo::PgChannelsRepo, pg_side_effect_context::PgChannelSideEffectContext,
};
use connection_gateway_client::ConnectionGatewayClient;
use document_storage_service_client::DocumentStorageServiceClient;
use entity_access_core::service::EntityAccessServiceImpl;
use entity_access_outbound::PgAccessRepository;
use loops_client::LoopsClient;
use macro_auth::middleware::decode_jwt::JwtValidationArgs;
use notification_core::service::SqsNotificationIngress;
use notification_outbound::queue::SqsQueue;
use notification_outbound::rate_limit::RedisRateLimitAdapter;
use rate_limit_core::service::RateLimitServiceImpl;
use secretsmanager_client::SecretManager;
use service_urls::AppServiceUrl;
use service_urls::{
    ConnectionGatewayUrl, DocumentStorageServiceUrl, EmailServiceUrl, GoogleOauthAuthorizationUrl,
    StaticFilePublicUrl, StaticFileServiceUrl,
};
use sqlx::postgres::PgPoolOptions;
use static_file_service_client::StaticFileServiceClient;
use {
    channels_core::service::ChannelServiceImpl,
    channels_core::side_effects::ChannelSideEffectService,
    channels_core::side_effects::SpawnedChannelEventDispatcher,
};
use {
    contacts_core::list_writes::ContactListWrites, contacts_core::list_writes::ListWritesGate,
    contacts_core::service::SqsContactsIngress, contacts_outbound::ingress::SqsContactsQueue,
};
use {
    entity_registry_core::EntityRegistryServiceImpl,
    entity_registry_outbound::pg_entity_registry_repo::PgEntityRegistryRepository,
};
use {
    foreign_entity_core::service::ForeignEntityServiceImpl,
    foreign_entity_outbound::pg_foreign_entity_repo::PgForeignEntityRepo,
};
use {
    github_core::service::GithubLinkConfig, github_core::service::GithubLinkServiceImpl,
    github_outbound::github_auth_client::GithubAuthImpl,
    github_outbound::github_oauth_client::GithubOauthImpl,
    github_outbound::pg_github_repo::PgGithubRepo,
};
use {
    github_pull_requests_core::service::GithubPullRequestServiceImpl,
    github_pull_requests_outbound::pg_github_pull_request_repo::PgGithubPullRequestRepo,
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
use {
    native_app_service_core::models::PlatformData,
    native_app_service_core::service::NativeAppServiceImpl,
    native_app_service_outbound::DefaultBundleFetcher,
};
use {
    roles_and_permissions_core::service::UserRolesAndPermissionsServiceImpl,
    roles_and_permissions_outbound::pgpool::MacroDB,
};
use {
    teams_core::team_service::TeamServiceImpl,
    teams_outbound::contacts_enqueuer::ContactsIngressEnqueuer,
    teams_outbound::customer_repo::CustomerRepositoryImpl,
    teams_outbound::team_analytics::AnalyticsClientTeamAnalytics,
    teams_outbound::team_repo::TeamRepositoryImpl,
};

use {
    gtm_invite_core::service::GtmInviteServiceImpl,
    gtm_invite_outbound::pg_gtm_invite_repo::PgGtmInviteRepo,
};
use {
    referral_core::service::ReferralServiceImpl,
    referral_outbound::pg_referral_repo::PgReferralRepo,
};
use {
    system_status_core::service::SystemStatusServiceImpl,
    system_status_outbound::connection_gateway_broadcaster::ConnectionGatewayStatusBroadcaster,
    system_status_outbound::pg_system_status_repo::PgSystemStatusRepo,
};
use {
    user_language_core::service::UserLanguageServiceImpl,
    user_language_outbound::pg_user_language_repo::PgUserLanguageRepo,
};

use crate::{
    api::{
        self,
        context::{
            ApiContext, AuthorizationService, MacroApiTokenContext, MacroApiTokenExpirySeconds,
            MacroApiTokenIssuer, MacroApiTokenPrivateSecretKey, StripeWebhookSecretKey,
        },
    },
    config::{Config, Environment},
    microsoft_token_cipher::{EnvelopeMicrosoftTokenCipher, MicrosoftTokenCipher},
    outbound::team_owned_entity_cleanup::{
        TeamOwnedEntityCleanupAdapter, TeamOwnedEntityCleanupConfig,
    },
};
use std::{sync::Arc, time::Duration};
use tokio_util::{sync::CancellationToken, task::TaskTracker};

/// Build the service from the environment and serve until shutdown.
// Not a `pub async fn`: see CS-73.
pub fn run() -> impl Future<Output = anyhow::Result<()>> {
    run_server()
}

async fn run_server() -> anyhow::Result<()> {
    let env = Environment::new_or_prod();

    // One SDK config is sufficient for every AWS client in this process.
    let aws_config = macro_aws_config::get_macro_aws_config().await;
    let secretsmanager_client = secretsmanager_client::SecretsManager::new(
        aws_sdk_secretsmanager::Client::new(&aws_config),
    );

    // Parse our configuration from the environment.
    let config = Config::from_env().context("expected to be able to generate config")?;
    let account_link_state_key = config.account_link_state_key()?;
    let signup_policy = Arc::new(
        config
            .signup_policy()
            .context("invalid signup policy configuration")?,
    );
    let gtm_invite_config = config
        .gtm_invite_config()
        .context("invalid GTM invite link configuration")?;
    let microsoft_credentials = config
        .microsoft_credentials()
        .context("invalid Microsoft OAuth configuration")?;
    let microsoft_token_cipher = microsoft_credentials.as_ref().map(|credentials| {
        Arc::new(EnvelopeMicrosoftTokenCipher::new(
            macro_kms::AwsKms::new(&aws_config),
            credentials.token_kms_key_id.clone(),
        )) as Arc<dyn MicrosoftTokenCipher>
    });

    // A separate KMS key from the Microsoft one by design: sharing it would
    // grant whatever decrypts Cursor keys access to the key protecting
    // everyone's mailbox credentials.
    // Agents' own API keys share it: they are read by the same agent harness
    // and protected by the same IAM grants.
    let cursor_api_key_cipher = Arc::new(cursor_api_key::cipher::CursorApiKeyCipher::writer(
        macro_kms::AwsKms::new(&aws_config),
        config.cursor_api_key_kms_key_id()?.parse()?,
    ));

    let internal_api_key = config.internal_api_key.clone();

    let stripe_webhook_secret = secretsmanager_client
        .get_maybe_secret_value(env, StripeWebhookSecretKey::new()?)
        .await?;

    tracing::trace!("initialized config");

    let (min_connections, max_connections): (u32, u32) = match config.environment {
        Environment::Production => (5, 25),
        Environment::Develop => (1, 25),
        Environment::Local => (1, 10),
    };

    let db = PgPoolOptions::new()
        .min_connections(min_connections)
        .max_connections(max_connections)
        .connect(&config.database_url)
        .await
        .context("could not connect to db")?;

    tracing::trace!(
        min_connections,
        max_connections,
        "initialized db connection"
    );

    // Macro API token
    let macro_api_token_private_key = secretsmanager_client
        .get_maybe_secret_value(config.environment, MacroApiTokenPrivateSecretKey::new()?)
        .await?;

    let fusionauth_api_key = match config.environment {
        Environment::Local => config.fusionauth_api_key_secret_key.to_string().clone(),
        _ => secretsmanager_client
            .get_secret_value(&config.fusionauth_api_key_secret_key)
            .await
            .context("unable to get secret")?
            .to_string(),
    };

    let fusionauth_client_secret = match config.environment {
        Environment::Local => config.fusionauth_client_secret_key.to_string().clone(),
        _ => secretsmanager_client
            .get_secret_value(&config.fusionauth_client_secret_key)
            .await
            .context("unable to get secret")?
            .to_string(),
    };

    let stripe_client_secret = match config.environment {
        Environment::Local => config.stripe_secret_key.to_string().clone(),
        _ => secretsmanager_client
            .get_secret_value(&config.stripe_secret_key)
            .await
            .context("unable to get secret")?
            .to_string(),
    };

    let google_client_secret = match config.environment {
        Environment::Local => config.google_client_secret_key.to_string().clone(),
        _ => secretsmanager_client
            .get_secret_value(&config.google_client_secret_key)
            .await
            .context("unable to get google client secret")?
            .to_string(),
    };

    let fusionauth_public_url = config
        .fusionauth_public_url
        .value()
        .unwrap_or(config.fusionauth_base_url.as_ref())
        .to_owned();
    let auth_client = fusionauth::FusionAuthClient::new(
        fusionauth_api_key,
        config.fusionauth_client_id.to_string().clone(),
        fusionauth_client_secret,
        config.fusionauth_base_url.to_string().clone(),
        config.fusionauth_oauth_redirect_uri.to_string().clone(),
        config.google_client_id.to_string().clone(),
        google_client_secret,
    )
    .with_public_url(fusionauth_public_url);
    let auth_client = match microsoft_credentials {
        Some(credentials) => auth_client.with_microsoft_credentials(
            credentials.client_id,
            credentials.client_secret,
            credentials.tenant_id,
        ),
        None => auth_client,
    };
    tracing::trace!("initialized auth client");
    // Gates new Outlook connections per user (`enable-outlook`). Without a
    // PostHog key the deployment switch alone decides.
    let feature_flags = config
        .posthog_api_key()
        .map(|key| {
            feature_flags_outbound::posthog::PostHogFeatureFlags::new(
                config.posthog_host.value().unwrap_or(DEFAULT_POSTHOG_HOST),
                key.to_owned(),
                Duration::from_secs(3),
                config.environment,
            )
        })
        .transpose()
        .map_err(|error| anyhow!("invalid feature flag configuration: {error}"))?;
    let microsoft_auth = microsoft_token_cipher.map(|cipher| {
        use crate::{
            domain::microsoft::{MicrosoftAuth, MicrosoftAuthService},
            outbound::microsoft::{MicrosoftOAuthProvider, PgMicrosoftGrants},
        };
        Arc::new(
            MicrosoftAuthService::new(
                PgMicrosoftGrants::new(db.clone()),
                MicrosoftOAuthProvider::new(
                    Arc::new(auth_client.clone()),
                    account_link_state_key.clone(),
                ),
                cipher,
            )
            .with_connections_enabled(config.outlook_connections_enabled)
            .with_feature_flags(feature_flags.clone()),
        ) as Arc<dyn MicrosoftAuth>
    });

    let static_file_service_client = Arc::new(StaticFileServiceClient::with_timeout(
        config.service_internal_auth_key.to_string(),
        StaticFileServiceUrl::new()?.to_string(),
        std::time::Duration::from_secs(10),
    ));
    let static_file_public_url = StaticFilePublicUrl::new()?.to_string();
    let google_authorization_url = url::Url::parse(GoogleOauthAuthorizationUrl::new()?.as_str())
        .context("Google OAuth authorization URL is not a URL")?;
    let document_storage_service_client = DocumentStorageServiceClient::new(
        config.service_internal_auth_key.to_string().clone(),
        DocumentStorageServiceUrl::new()?.to_string(),
    );
    tracing::trace!("initialized document storage service client");

    let email_service_client =
        email_outbound::EmailServiceHttpClient::new(EmailServiceUrl::new()?.to_string());
    tracing::trace!("initialized email service client");

    let macro_cache_client =
        macro_cache_client::MacroCache::new(config.redis_uri.to_string().as_str());

    tracing::trace!("initialized redis client");

    let stripe_client = stripe::Client::new(stripe_client_secret);
    tracing::trace!("initialized stripe client");

    // `from_env` routes to local SMTP (Mailpit) when SMTP_HOST is set, else SES.
    let ses_client = ses_client::Ses::from_env(
        aws_sdk_sesv2::Client::new(&aws_config),
        &config.environment.to_string(),
    );

    let jwt_args =
        JwtValidationArgs::new_with_secret_manager(config.environment, &secretsmanager_client)
            .await?;
    let authorization_state = MacroAuthorizationState::new(Arc::new(AuthorizationService::new(
        MacroAuthJwtValidator::new(jwt_args.clone()),
        InternalAuthConfig {
            api_key: internal_api_key.to_string(),
            default_user_id: None,
        },
        macro_authorization_core::ports::NoBotAuthorizer,
        PgUserApiKeyAuthorizer::new(PgUserApiKeyAuthorizationRepo::new(db.clone())),
    )));

    let redis_client = redis::Client::open(config.redis_uri.to_string().as_str())
        .context("failed to create redis client")?;
    let redis_multiplexed_conn = redis_client
        .get_multiplexed_async_connection()
        .await
        .context("failed to get multiplexed redis connection")?;

    let notification_queue = macro_queues::NotificationIngressQueue::new();
    let search_event_queue = macro_queues::SearchEventQueue::new();
    let link_manager_queue = macro_queues::LinkManagerQueue::new();
    let email_backfill_queue = macro_queues::EmailBackfillQueue::new();
    let ingress_queue = SqsQueue::new(
        aws_sdk_sqs::Client::new(&macro_aws_config::get_macro_aws_config().await),
        notification_queue.to_string(),
    );
    let notification_ingress_service = SqsNotificationIngress {
        queue: ingress_queue,
    };
    tracing::trace!("initialized notification ingress service");

    let sqs_client = sqs_client::SQS::new(aws_sdk_sqs::Client::new(&aws_config))
        .search_event_queue(&search_event_queue)
        .email_link_manager_queue(&link_manager_queue)
        .email_backfill_queue(&email_backfill_queue);
    tracing::trace!("initialized sqs client");

    // Initialize analytics client with configured providers
    let analytics_client = Arc::new(AnalyticsClient::new(AnalyticsClientConfig {
        google_analytics: config
            .ga_measurement_id
            .value()
            .zip(config.ga_api_secret.value())
            .map(|(measurement_id, api_secret)| {
                tracing::info!("configuring Google Analytics");
                GoogleAnalyticsConfig {
                    measurement_id: measurement_id.to_string(),
                    api_secret: api_secret.to_string(),
                }
            }),
        meta: match config.environment {
            Environment::Production => config
                .meta_pixel_id
                .value()
                .zip(config.meta_access_token.value())
                .map(|(pixel_id, access_token)| {
                    tracing::info!("configuring Meta Conversions API");
                    MetaConfig {
                        pixel_id: pixel_id.to_string(),
                        access_token: access_token.to_string(),
                        test_event_code: config.meta_test_event_code.value().map(str::to_string),
                    }
                }),
            Environment::Develop | Environment::Local => {
                tracing::info!("skipping Meta Conversions API outside production");
                None
            }
        },
        posthog: config.posthog_api_key().map(|api_key| {
            tracing::info!("configuring PostHog");
            PostHogConfig {
                api_key: api_key.to_string(),
                host: config
                    .posthog_host
                    .value()
                    .unwrap_or(DEFAULT_POSTHOG_HOST)
                    .to_string(),
            }
        }),
    }));
    tracing::trace!("initialized analytics client");

    // Initialize Loops client. Production and develop sign-ups are added to
    // Loops; on localhost, or wherever no API key is configured, this is a
    // no-op. Note there is one Loops audience — a develop sign-up creates a
    // real contact and can trigger live workflows, so leave the key unset in
    // any environment that should not send.
    let loops_client = match (config.environment, config.loops_api_key.value()) {
        (Environment::Production | Environment::Develop, Some(api_key)) => {
            tracing::info!("configuring Loops");
            LoopsClient::new(api_key.to_string())
        }
        _ => LoopsClient::noop(),
    };
    tracing::trace!("initialized loops client");

    let user_roles_and_permissions_macro_db = MacroDB::new(db.clone());

    let user_roles_and_permissions_service =
        UserRolesAndPermissionsServiceImpl::new(user_roles_and_permissions_macro_db);

    let stripe_prices = api::StripePrices {
        premium: config.stripe_price_id.to_string(),
        max: config.stripe_max_price_id.value().map(str::to_owned),
        max_monthly: config
            .stripe_max_monthly_price_id
            .value()
            .map(str::to_owned),
        max_yearly: config.stripe_max_yearly_price_id.value().map(str::to_owned),
        business_monthly: config
            .stripe_business_monthly_price_id
            .value()
            .map(str::to_owned),
        business_yearly: config
            .stripe_business_yearly_price_id
            .value()
            .map(str::to_owned),
    };
    let seat_prices = stripe_prices.seat_prices()?;
    for plan in [
        teams_core::model::SeatPlan::Business,
        teams_core::model::SeatPlan::Max,
    ] {
        if !seat_prices.is_sold(plan) {
            tracing::warn!(%plan, "no Stripe price is set for this plan; it cannot be sold");
        }
    }

    let teams_repo_impl = TeamRepositoryImpl::new(db.clone());
    let customer_repo_impl =
        CustomerRepositoryImpl::new(stripe_client.clone(), seat_prices.clone(), db.clone());
    let favorites_service = favorites_core::service::FavoritesServiceImpl::new(
        favorites_outbound::pg_favorites_repo::PgFavoritesRepo::new(db.clone()),
    );
    let team_crm_settings_repo_impl =
        teams_outbound::team_crm_settings_repo::TeamCrmSettingsRepositoryImpl::new(db.clone());

    let notification_ingress_service = Arc::new(notification_ingress_service);

    let crm_enqueuer = teams_outbound::crm_enqueuer::SqsCrmEnqueuer::new(sqs_client.clone());
    let sqs_client = Arc::new(sqs_client);
    // Channels, team membership and account deletion send list-aware directory
    // changes, which wait for `contacts-list-writes`; their legacy messages do not.
    let contacts_ingress = Arc::new(ListWritesGate {
        inner: SqsContactsIngress {
            queue: SqsContactsQueue::new(
                aws_sdk_sqs::Client::new(&aws_config),
                macro_queues::ContactsQueue::new().to_string(),
            ),
        },
        writes: ContactListWrites::new(config.environment, feature_flags.clone()),
    });
    let contacts_enqueuer = ContactsIngressEnqueuer::new(contacts_ingress.clone());
    let team_analytics = AnalyticsClientTeamAnalytics::new(analytics_client.clone());
    let event_broker_tracker = TaskTracker::new();
    let macro_event_broker = MacroEventBrokerService::new(
        KafkaEventPublisher::new(config.kafka_brokers.as_ref())
            .context("failed to create kafka event publisher")?,
        macro_event_broker_outbound::spawner::TrackedSpawner::new(event_broker_tracker.clone()),
    );
    let entity_access_service_impl = Arc::new(EntityAccessServiceImpl::new(
        PgAccessRepository::new(db.clone()),
    ));
    let connection_gateway_client = Arc::new(ConnectionGatewayClient::new(
        config.service_internal_auth_key.to_string(),
        ConnectionGatewayUrl::new()?.to_string(),
    ));
    // Authentication creates channels and posts support welcome messages in-process, so its
    // channel service must dispatch the same realtime, notification, contact, and broker side
    // effects as the document-storage channel API. Channel broker events drive live search
    // indexing.
    let channel_side_effects = ChannelSideEffectService::new(
        PgChannelSideEffectContext::new(db.clone()),
        ConnectionGatewayChannelRealtimePublisher::new(connection_gateway_client.clone()),
        NotificationChannelSender::new(notification_ingress_service.clone()),
        ContactsChannelDispatcher::new(contacts_ingress.clone()),
    )
    .with_macro_event_broker(macro_event_broker.clone());
    let channel_event_dispatcher = SpawnedChannelEventDispatcher::new(channel_side_effects);
    let channel_service = ChannelServiceImpl::with_dependencies(
        PgChannelsRepo::new(db.clone()),
        channel_event_dispatcher.clone(),
        PgChannelReferenceSharePermissions::new(db.clone(), entity_access_service_impl.clone()),
    );
    // The welcome message goes through the shared message service so it gets the
    // same persistence and delivery as every other channel message.
    let channel_messages: Arc<dyn messages_core::api::MessageCommands> = Arc::new(
        messages_core::service::MessageService::new(
            messages_outbound::pg_message_repo::PgMessageRepository::new(db.clone())
                .with_initiatives(project_outbound::InitiativeMessageParentReader::new(
                    project_outbound::PgInitiativeRepo::new(db.clone()),
                ))
                .with_crm(crm_outbound::lookup::PgCrmParentReader::new(db.clone())),
            messages_core::effects::MessageEffects::new(
                messages_outbound::broker::BrokerMessagePublisher::new(macro_event_broker.clone()),
                messages_core::ports::NoMessageEventPublisher,
                channels_core::message_delivery::ChannelMessageDelivery::new(
                    PgChannelsRepo::new(db.clone()),
                    channel_event_dispatcher,
                    PgChannelReferenceSharePermissions::new(
                        db.clone(),
                        entity_access_service_impl.clone(),
                    ),
                    messages_outbound::connection_gateway::ConnectionGatewayMessages(
                        connection_gateway_client.clone(),
                    ),
                    channels_outbound::pg_agent_creations::PgAgentCreations::new(db.clone()),
                ),
            ),
        )
        .with_group_recipients(channels_core::group_mentions::ChannelGroupRecipients(
            PgChannelsRepo::new(db.clone()),
        ))
        .with_references(
            messages_outbound::entity_access_audience::EntityAccessMessageReferences(
                (*entity_access_service_impl).clone(),
            ),
        )
        .with_media_sizes(
            messages_outbound::static_media_sizes::StaticFileMediaSizes::new(
                (*static_file_service_client).clone(),
            ),
        ),
    );

    let foreign_entity_service =
        ForeignEntityServiceImpl::new(PgForeignEntityRepo::new(db.clone()));

    let github_link_service_impl = GithubLinkServiceImpl::new(
        PgGithubRepo::new(db.clone()),
        GithubOauthImpl::default(),
        GithubAuthImpl::new(auth_client.clone(), redis_multiplexed_conn),
        GithubPullRequestServiceImpl::new(
            foreign_entity_service,
            PgGithubPullRequestRepo::new(db.clone()),
        )
        .with_event_publisher(
            github_pull_requests_core::broker::BrokerGithubPullRequestPublisher(
                macro_event_broker.clone(),
            ),
        ),
        GithubLinkConfig {
            client_id: config.github_client_id.to_string(),
            client_secret: config.github_client_secret.to_string(),
            idp_id: config.github_idp_id.to_string(),
        },
    );

    let rate_limit = RateLimitServiceImpl {
        repo: RedisRateLimitAdapter {
            redis: redis_client,
        },
    };
    let user_language_service = Arc::new(UserLanguageServiceImpl::new(PgUserLanguageRepo::new(
        db.clone(),
    )));

    // Invites that turn into teammates and referrals that sign up earn the
    // inviter AI credit (or more free allowance).
    let invite_rewards = crate::outbound::invite_rewards::BillingInviteRewards::new(
        ai_billing_core::InviteRewardService::new(
            ai_billing_outbound::RolesTeamsEntitlementSource::new(
                user_roles_and_permissions_service.clone(),
                teams_repo_impl.clone(),
            ),
            ai_billing_outbound::PgCreditGrantRepo::new(db.clone()),
            ai_billing_outbound::PgCreditGrantRepo::new(db.clone()),
        ),
    );
    let referral_service = ReferralServiceImpl {
        repo: PgReferralRepo::new(db.clone()),
        rewarder: invite_rewards.clone(),
        notification_ingress: notification_ingress_service.clone(),
    };
    let gtm_invite_service = GtmInviteServiceImpl {
        repo: PgGtmInviteRepo::new(db.clone()),
        config: gtm_invite_config,
    };
    let system_status_service = Arc::new(SystemStatusServiceImpl::new(
        PgSystemStatusRepo::new(db.clone()),
        ConnectionGatewayStatusBroadcaster::new(connection_gateway_client.clone()),
    ));

    let codex_connection = if let Some(key_id) = config.codex_oauth_kms_key_id() {
        let cipher = Arc::new(codex_connection_outbound::cipher::KmsStateCipher::writer(
            macro_kms::AwsKms::new(&aws_config),
            key_id.parse::<macro_kms::KmsKeyId>()?,
        ));
        let repository = Arc::new(
            codex_connection_outbound::postgres::PostgresRepository::new(db.clone(), cipher),
        );
        let provider = codex_cloud_agents_outbound::openai::OpenAi::new()
            .map_err(|_| anyhow::anyhow!("failed to initialize Codex OAuth client"))?;
        Some(Arc::new(codex_connection_core::ConnectionServiceImpl::new(
            repository, provider,
        ))
            as Arc<dyn codex_connection_core::ConnectionService>)
    } else {
        None
    };

    let plan_customer =
        CustomerRepositoryImpl::new(stripe_client.clone(), seat_prices.clone(), db.clone());
    let stripe_client = Arc::new(stripe_client);
    let plan_gateway = crate::outbound::subscription_plan::StripePlanGateway::new(
        db.clone(),
        stripe_client.clone(),
        seat_prices.clone(),
        plan_customer,
        crate::outbound::subscription_billing::StripeBillingReader::new(
            teams_repo_impl.clone(),
            seat_prices.clone(),
        ),
    );
    let subscription_plan = Arc::new(crate::service::subscription_plan::PlanService::new(
        plan_gateway.clone(),
    ));
    let subscription_status = Arc::new(
        crate::service::subscription_status::SubscriptionStatusService::new(
            ai_billing_outbound::RolesTeamsEntitlementSource::new(
                user_roles_and_permissions_service.clone(),
                teams_repo_impl.clone(),
            ),
            plan_gateway,
            feature_flags
                .clone()
                .map(hosted_runtimes_core::rollout::ComputerRollout::new)
                .unwrap_or_default()
                .with_allowlist(config.computer_rollout_allowlist()?),
        ),
    );
    let gtm_invite_service = Arc::new(gtm_invite_service);
    let subscription_checkout =
        Arc::new(crate::service::subscription_checkout::CheckoutService::new(
            crate::outbound::subscription_checkout::StripeCheckoutGateway::new(
                db.clone(),
                stripe_client.clone(),
                gtm_invite_service.clone(),
                seat_prices.clone(),
            ),
        ));
    let ai_payment_gateway = ai_billing_outbound::StripePaymentGateway::new(stripe_client.clone());
    let ai_pricing = config.ai_pricing();
    let ai_billing_service = Arc::new(
        ai_billing_core::BillingServiceImpl::new(
            ai_billing_outbound::RolesTeamsEntitlementSource::new(
                user_roles_and_permissions_service.clone(),
                teams_repo_impl.clone(),
            ),
            ai_billing_outbound::PgUsageReader::new(db.clone()),
            ai_billing_outbound::PgBillingRepo::new(db.clone(), ai_pricing),
            ai_payment_gateway.clone(),
            ai_pricing,
        )
        .with_enforcement(config.enable_ai_usage_enforcement)
        .with_billing(config.enable_ai_usage_billing)
        // Live usage meters hear of every committed billing change.
        .with_change_publisher(Arc::new(ai_billing_outbound::PgUsageChangePublisher::new(
            db.clone(),
        ))),
    );
    // The floor under every settlement request: on a schedule, settle
    // everyone who recorded counted usage recently, whose period just closed,
    // or who holds a reload that was never collected. Settlement is
    // idempotent and serialized per payer in the database, so replicas may
    // sweep concurrently. Not started while billing is off: every settlement
    // would return before reading anything.
    let settlement_sweep = config.enable_ai_usage_billing.is_enabled().then(|| {
        tokio::spawn(ai_billing_inbound::run_settlement_sweep(
            ai_billing_core::SettlementSweep::new(
                ai_billing_service.clone(),
                ai_billing_outbound::PgSettlementCandidates::new(db.clone()),
                ai_billing_outbound::RolesTeamsEntitlementSource::new(
                    user_roles_and_permissions_service.clone(),
                    teams_repo_impl.clone(),
                ),
            ),
            ai_billing_inbound::SETTLEMENT_SWEEP_INITIAL_DELAY,
            ai_billing_inbound::SETTLEMENT_SWEEP_INTERVAL,
        ))
    });
    if settlement_sweep.is_none() {
        tracing::info!("ai billing settlement sweep not started: ENABLE_AI_USAGE_BILLING is off");
    }
    let document_storage_service_client = Arc::new(document_storage_service_client);
    // The harness and scheduled-action services validate the fleet-wide
    // internal key, not this service's own inbound key.
    let internal_key = config.service_internal_auth_key.to_string();
    let harness_url = service_urls::AgentHarnessServiceUrl::new()?.to_string();
    let scheduled_action_url = service_urls::ScheduledActionServiceUrl::new()?.to_string();
    let agent_mailboxes = crate::outbound::agent_mailboxes::EmailServiceAgentMailboxes::new(
        &service_urls::EmailServiceUrl::new()?,
        internal_key.clone(),
    )
    .map_err(|error| anyhow::anyhow!("{error:?}"))?;
    let agent_connections = crate::outbound::agent_connections::CognitionAgentConnections::new(
        &service_urls::DocumentCognitionServiceUrl::new()?,
        internal_key.clone(),
    )
    .map_err(|error| anyhow::anyhow!("{error:?}"))?;
    let team_owned_entity_cleanup = TeamOwnedEntityCleanupAdapter::new(
        Arc::new(
            passwords_outbound::postgres::PgRepository::new(db.clone())
                .map_err(|_| anyhow::anyhow!("invalid Passwords metadata pool capacity"))?,
        ),
        PgBotsRepo::new(db.clone()),
        EntityRegistryServiceImpl::new(PgEntityRegistryRepository::new(db.clone())),
        document_storage_service_client.clone(),
        TeamOwnedEntityCleanupConfig {
            internal_key: internal_key.clone(),
            harness_url: harness_url.clone(),
            scheduled_action_url: scheduled_action_url.clone(),
        },
        // Needs only the repository: the computer service is built after the
        // team service whose plan it checks.
        Arc::new(hosted_runtimes_core::service::TeamComputerRelease::new(
            hosted_runtimes_outbound::pg::PgComputerRepo::new(db.clone()),
            hosted_runtimes_core::service::SystemClock,
        )),
    )
    .map_err(|error| anyhow::anyhow!("{error:?}"))?;
    let crm_access_rollout: Arc<dyn teams_core::crm_member_access::CrmAccessRollout> =
        match feature_flags.clone() {
            Some(flags) => Arc::new(crate::outbound::crm_member_access::FlaggedCrmAccessRollout(
                flags,
            )),
            None => Arc::new(teams_core::crm_member_access::DisabledCrmAccessRollout),
        };
    let teams_service_impl = TeamServiceImpl::new_with_analytics(
        teams_repo_impl.clone(),
        customer_repo_impl,
        crate::outbound::team_channels::ChannelServiceTeamChannels(channel_service.clone()),
        user_roles_and_permissions_service.clone(),
        notification_ingress_service.clone(),
        crm_enqueuer,
        team_crm_settings_repo_impl,
        team_analytics,
    )
    .with_contacts_enqueuer(contacts_enqueuer)
    .with_event_broker(macro_event_broker.clone())
    .with_open_seat_release(teams_outbound::billing_seats::BillingOpenSeatRelease(
        (*ai_billing_service).clone(),
    ))
    .with_owned_entity_cleanup(team_owned_entity_cleanup)
    .with_crm_access_rollout(crm_access_rollout)
    .with_invite_rewarder(Arc::new(invite_rewards));
    let computer_rollout = feature_flags
        .clone()
        .map(hosted_runtimes_core::rollout::ComputerRollout::new)
        .unwrap_or_default()
        .with_allowlist(config.computer_rollout_allowlist()?);
    let computer_repo = hosted_runtimes_outbound::pg::PgComputerRepo::new(db.clone());
    let teams_service = Arc::new(teams_service_impl);
    let computer_service = Arc::new(
        hosted_runtimes_core::service::ComputerService::new(
            computer_repo.clone(),
            crate::outbound::paid_plan::TeamPaidPlan::new((*teams_service).clone()),
            hosted_runtimes_core::service::SystemClock,
            computer_repo,
        )
        .with_rollout(computer_rollout),
    );
    // Agent teammates: off for every admin unless `enable-agent-teammates`
    // is on for them in PostHog.
    let team_agents_service = Arc::new(team_agents_core::service::TeamAgentServiceImpl::new(
        team_agents_outbound::pg_team_agents_repo::PgTeamAgentsRepo::new(db.clone()),
        team_agents_outbound::team_membership::TeamsMembership::new(teams_service.clone()),
        team_agents_outbound::agent_api_keys::UserApiKeys::new(Arc::new(
            user_api_key_core::service::UserApiKeyServiceImpl::new(
                user_api_key_outbound::pg_user_api_keys_repo::PgUserApiKeysRepo::new(db.clone()),
            ),
        )),
        team_agents_outbound::agent_git_repos::AgentGitRepos::new(
            agent_git_outbound::client::AgentGitClient::new(
                service_urls::AgentGitServiceUrl::new()?.to_string(),
                internal_key.clone(),
            )
            .map_err(|error| anyhow::anyhow!("{error:?}"))?,
        ),
        team_agents_outbound::hosted_runtimes_computers::HostedRuntimesComputers::new(
            computer_service.clone(),
            hosted_runtimes_outbound::pg::PgComputerRepo::new(db.clone()),
        ),
        agent_credentials::rollout::PgAgentCreators::new(db.clone()),
        feature_flags.clone(),
        team_agents_outbound::setup_notices::IngressSetupNotices::new(
            notification_ingress_service.clone(),
            team_agents_outbound::pg_team_agents_repo::PgTeamAgentsRepo::new(db.clone()),
        ),
        agent_mailboxes.clone(),
        agent_connections,
        team_agents_outbound::agent_addresses::AgentAddresses {
            environment: config.environment,
        },
        crate::outbound::agent_picture_events::BrokerAgentPictureEvents(macro_event_broker.clone()),
    ));
    let team_agent_oversight = Arc::new(team_agents_core::oversight::AgentOversight::new(
        team_agents_outbound::pg_team_agents_repo::PgTeamAgentsRepo::new(db.clone()),
        feature_flags.clone(),
        team_agents_outbound::email_service_mail::EmailServiceMailReader::new(
            &service_urls::EmailServiceUrl::new()?,
            internal_key.clone(),
        )
        .map_err(|error| anyhow::anyhow!("{error:?}"))?,
        team_agents_outbound::billing_model_costs::BillingAgentModelCosts(
            ai_billing_outbound::PgUsageReader::new(db.clone()),
        ),
    ));
    let team_agent_own_costs = Arc::new(team_agents_core::own_costs::AgentOwnCosts::new(
        team_agents_outbound::pg_team_agents_repo::PgTeamAgentsRepo::new(db.clone()),
        agent_credentials::rollout::PgAgentCreators::new(db.clone()),
        feature_flags.clone(),
        team_agents_outbound::billing_model_costs::BillingAgentModelCosts(
            ai_billing_outbound::PgUsageReader::new(db.clone()),
        ),
    ));
    let team_agent_owner_time_zone =
        Arc::new(team_agents_core::owner_time_zone::AgentOwnerTimeZones::new(
            team_agents_outbound::pg_team_agents_repo::PgTeamAgentsRepo::new(db.clone()),
            team_agents_outbound::team_membership::TeamsMembership::new(teams_service.clone()),
            agent_credentials::rollout::PgAgentCreators::new(db.clone()),
            feature_flags.clone(),
            team_agents_outbound::calendar_time_zones::CalendarTimeZones(
                calendar_events_core::service::CalendarService::new(
                    calendar_events_outbound::pg::PgCalendarRepository::new(db.clone()),
                ),
            ),
        ));
    let shown_emails = Arc::new(crate::domain::shown_emails::ShownEmails::new(
        agent_mailbox_outbound::pg::PgAgentMailboxRepository::new(db.clone()),
    ));
    let domain_notice_service = Arc::new(teams_core::domain_notice::DomainNoticeServiceImpl::new(
        // The notice goes to the admin's email correspondents, read from
        // the legacy graph or the list-aware tables by the admin's
        // `contacts-list-reads` flag; without a PostHog key, the legacy
        // graph.
        teams_outbound::colleague_directory::ContactsColleagueDirectory::new(
            contacts_core::list_reads::FlaggedContactReads::new(
                Arc::new(contacts_core::service::ContactsDomainService {
                    repository: contacts_outbound::repository::DbContactsRepository::new(
                        db.clone(),
                    ),
                    notifier: None::<contacts_outbound::gateway::ConnectionGatewayNotifier>,
                }),
                Arc::new(contacts_outbound::repository::DbContactsRepository::new(
                    db.clone(),
                )),
                contacts_core::list_reads::ContactListReads::optional(feature_flags.clone()),
            ),
        ),
        teams_core::join_announcement::JoinAnnouncementServiceImpl::new(
            teams_outbound::join_announcement_repo::JoinAnnouncementRepositoryImpl::new(db.clone()),
            SqsNotificationIngress {
                queue: SqsQueue::new(
                    aws_sdk_sqs::Client::new(&aws_config),
                    notification_queue.to_string(),
                ),
            },
        ),
    ));
    // Reminds people of team invites they have not answered. Replicas claim
    // disjoint invites, so every replica sweeps.
    let invite_reminders_stop = CancellationToken::new();
    let invite_reminders = TaskTracker::new();
    invite_reminders.spawn(
        teams_inbound::invite_reminder_worker::run_invite_reminder_sweep(
            teams_service.clone(),
            teams_inbound::invite_reminder_worker::INVITE_REMINDER_SWEEP_INITIAL_DELAY,
            teams_inbound::invite_reminder_worker::INVITE_REMINDER_SWEEP_INTERVAL,
            invite_reminders_stop.clone().cancelled_owned(),
        ),
    );
    invite_reminders.close();
    // Turns into computers the reservations whose purchase request stopped
    // before converting them. Conversion is idempotent, so every replica
    // runs it.
    let computer_workers_stop = CancellationToken::new();
    let computer_workers = TaskTracker::new();
    computer_workers.spawn(run_computer_reservation_confirm(
        computer_service.clone(),
        computer_workers_stop.clone(),
    ));
    // Takes back the agent teammate of a computer released after failing its
    // first start; only where a Firecracker fleet runs.
    if config.computer_agent_effects()? {
        tracing::info!("computers agents worker on");
        computer_workers.spawn(run_computer_agent_effects(
            computer_service.clone(),
            team_agents_service.clone(),
            computer_workers_stop.clone(),
        ));
    } else {
        tracing::info!("computers agents worker off (COMPUTERS_AGENT_EFFECTS unset)");
    }
    computer_workers.close();
    // The Stripe event inbox: the webhook stores events; every replica's
    // worker applies due cursors (leased, so replicas never collide), and
    // one replica a day runs the detect-only audit.
    let stripe_inbox_repo = stripe_inbox_outbound::pg::PgInbox::new(db.clone());
    let stripe_inbox_reader = Arc::new(stripe_inbox_outbound::stripe_api::StripeApiReader::new(
        stripe_client.clone(),
        STRIPE_INBOX_READS_PER_SECOND,
    ));
    let stripe_consumers = Arc::new(crate::outbound::stripe_consumers::StripeConsumers {
        prices: seat_prices.clone(),
        identity: crate::outbound::stripe_identity::PgStripeIdentity::new(db.clone()),
        customers: stripe_inbox_outbound::sdk::customers::StripeCustomers::new(
            stripe_inbox_repo.clone(),
            stripe_inbox_reader.clone(),
        ),
        roles: Arc::new(user_roles_and_permissions_service.clone()),
        teams: teams_service.clone(),
        billing: ai_billing_service.clone(),
        gtm: gtm_invite_service.clone(),
        analytics: analytics_client.clone(),
        stripe: stripe_client.clone(),
    });
    let stripe_inbox = Arc::new(stripe_inbox_outbound::sdk::service::InboxService::new(
        stripe_inbox_repo.clone(),
        stripe_inbox_reader,
        stripe_consumers,
        matches!(config.environment, Environment::Production),
    ));
    let stripe_audit = Arc::new(stripe_inbox_outbound::sdk::audit::AuditService::new(
        stripe_inbox_repo,
        Arc::new(stripe_inbox_outbound::stripe_api::StripeApiReader::new(
            stripe_client.clone(),
            STRIPE_AUDIT_READS_PER_SECOND,
        )),
        Arc::new(crate::outbound::stripe_audit::StripeDomainAudit {
            teams: teams_repo_impl.clone(),
            roles: Arc::new(user_roles_and_permissions_service.clone()),
            identity: crate::outbound::stripe_identity::PgStripeIdentity::new(db.clone()),
        }),
    ));
    let stripe_inbox_stop = CancellationToken::new();
    let stripe_inbox_tasks = TaskTracker::new();
    let stripe_inbox_wake = Arc::new(tokio::sync::Notify::new());
    stripe_inbox_tasks.spawn(stripe_inbox_outbound::pg_wake::listen(
        db.clone(),
        stripe_inbox_wake.clone(),
        stripe_inbox_stop.clone(),
    ));
    stripe_inbox_tasks.spawn(stripe_inbox_inbound::worker::run_inbox_worker(
        stripe_inbox.clone(),
        stripe_inbox_wake,
        stripe_inbox_stop.clone(),
    ));
    stripe_inbox_tasks.spawn(stripe_inbox_inbound::worker::run_audit(
        stripe_audit,
        stripe_inbox_inbound::worker::AUDIT_CHECK_INTERVAL,
        stripe_inbox_stop.clone(),
    ));
    stripe_inbox_tasks.close();
    let user_deletion = Arc::new(
        crate::outbound::user_deletion::UserDeletionAdapter::new(
            db.clone(),
            document_storage_service_client.clone(),
            teams_service.clone(),
            onboarding_outbound::pg_onboarding_repo::PgOnboardingRepo::new(db.clone()),
            contacts_ingress,
            stripe_client.clone(),
            internal_key,
            harness_url,
            scheduled_action_url,
            agent_mailboxes,
        )
        .map_err(|error| anyhow::anyhow!("{error:?}"))?,
    );

    // Cleanup continues while new connections are disabled or OAuth is unconfigured.
    let grant_repository = crate::outbound::microsoft::PgMicrosoftGrants::new(db.clone());
    let grant_cleanup = tokio::spawn(async move {
        let mut interval = tokio::time::interval(MICROSOFT_GRANT_CLEANUP_INTERVAL);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            interval.tick().await;
            if let Err(error) =
                crate::domain::microsoft::collect_expired_grants(&grant_repository).await
            {
                tracing::error!(?error, "Microsoft grant expiry cleanup failed");
            }
        }
    });

    // Releases the Google identity links of refused and lapsed Gmail connect
    // attempts; independent per round, so any replica may run it.
    let auth_client = Arc::new(auth_client);
    let identity_link_release = tokio::spawn({
        let attempts = crate::outbound::google_identity_links::PgIdentityLinkAttempts(db.clone());
        let remover =
            crate::outbound::google_identity_links::FusionAuthIdentityLinks(auth_client.clone());
        async move {
            let mut interval = tokio::time::interval(IDENTITY_LINK_RELEASE_INTERVAL);
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                interval.tick().await;
                // The round's span records its counts and any failure.
                let _ = crate::domain::google_identity_links::release_identity_links(
                    &attempts, &remover,
                )
                .await;
            }
        }
    });

    let agent_api_keys = Arc::new(agent_api_keys_core::AgentKeyService::new(
        agent_api_keys_outbound::PgAgentKeyRepo::new(db.clone()),
        agent_api_keys_outbound::KmsAgentKeyCipher::writer(
            macro_kms::AwsKms::new(&aws_config),
            config.cursor_api_key_kms_key_id()?.parse()?,
        ),
        agent_api_keys_outbound::EntitlementKeyPlans::new(
            ai_billing_outbound::RolesTeamsEntitlementSource::new(
                user_roles_and_permissions_service.clone(),
                teams_repo_impl.clone(),
            ),
        ),
    ));
    // Only to authorize changes to an agent's API key, with the agents' own
    // rule; agents themselves are created and edited in document storage.
    let bots = Arc::new(bots_core::service::BotServiceImpl::new(
        PgBotsRepo::new(db.clone()),
        macro_event_broker.clone(),
        harnesses_core::service::HarnessServiceImpl::new(
            harnesses_outbound::pg_harness_repo::PgHarnessRepo::new(db.clone()),
            hosted_runtimes_outbound::pg::PgComputerAgents::new(db.clone()),
        ),
    ));

    let github_link_service = Arc::new(github_link_service_impl);
    let ai_payment_gateway = Arc::new(ai_payment_gateway);
    // The internal API other services call over mTLS gRPC.
    let internal_rpc = Arc::new(crate::rpc::AuthRpc {
        auth_client: auth_client.clone(),
        microsoft_auth: microsoft_auth.clone(),
        github: github_link_service.clone(),
        billing: ai_billing_service.clone(),
        payments: ai_payment_gateway,
    });
    let internal_rpc_server = InternalRpcServer::start(
        &config.internal_rpc_credentials(),
        internal_rpc,
        team_agents_service.clone(),
        INTERNAL_RPC_PORT,
    )
    .await?;

    let server_result = api::setup_and_serve(
        ApiContext {
            inbox_connections: Arc::new(email_core::inbox_entitlement::InboxConnectionService(
                email_outbound::EmailPgRepo::new(
                    db.clone(),
                    std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
                        db.clone(),
                    )),
                ),
            )),
            db,
            github_link_service,
            auth_client,
            microsoft_auth,
            cursor_api_key_cipher,
            agent_api_keys,
            bots,
            codex_connection,
            macro_cache_client: Arc::new(macro_cache_client),
            stripe_client,
            subscription_checkout,
            subscription_plan,
            subscription_status,
            document_storage_service_client,
            static_file_service_client,
            static_file_public_url,
            user_deletion,
            email_service_client: Arc::new(email_service_client),
            ses_client: Arc::new(ses_client),
            notification_ingress_service,
            sqs_client,
            environment: config.environment,
            signup_policy,
            rate_limit_service: rate_limit,
            event_broker: macro_event_broker.clone(),
            email_connection_flags: feature_flags,
            calendar_scope_enabled: config.calendar_scope_enabled,
            google_authorization_url,
            account_link_state_key,
            jwt_args,
            authorization_state,
            token_context: MacroApiTokenContext {
                issuer: MacroApiTokenIssuer::new()?,
                macro_api_token_private_key,
                expiry_seconds: MacroApiTokenExpirySeconds::new()?
                    .as_ref()
                    .parse()
                    .context("failed to parse MACRO_API_TOKEN_EXPIRY_SECONDS as usize")?,
            },
            internal_api_key,
            stripe_webhook_secret,
            user_roles_and_permissions_service: Arc::new(user_roles_and_permissions_service),
            teams_service,
            stripe_inbox,
            computer_service,
            team_agents_service,
            team_agent_oversight,
            team_agent_own_costs,
            team_agent_owner_time_zone,
            shown_emails,
            domain_notice_service,
            channel_service: Arc::new(channel_service),
            channel_messages,
            favorites_service: Arc::new(favorites_service),
            entity_access_service: entity_access_service_impl,
            referral_service: Arc::new(referral_service),
            user_language_service,
            gtm_invite_service,
            system_status_service,
            native_app_service: Arc::new(NativeAppServiceImpl {
                bundle_fetcher: DefaultBundleFetcher::new(
                    AppServiceUrl::new_for_environment(config.environment)
                        .context("failed to resolve app service URL")?
                        .parse_url()
                        .context("failed to parse app service URL")?,
                ),
                bundle_policy: native_app_service_outbound::bundle_update_policy_from_env()
                    .map_err(|err| anyhow!("failed to load bundle update policy: {err}"))?,
                platform_data: PlatformData {
                    ios_development_team_id: IOS_DEVELOPMENT_TEAM_ID.to_string(),
                    ios_app_bundle_id: IOS_APP_BUNDLE_ID.to_string(),
                },
            }),
            loops_client: Arc::new(loops_client),
            analytics_client,
            stripe_prices,
            ai_billing_service,
        },
        config.port,
    )
    .await;

    grant_cleanup.abort();
    let _ = grant_cleanup.await;
    identity_link_release.abort();
    let _ = identity_link_release.await;
    // A sweep interrupted here leaves nothing half done: each settlement
    // step commits on its own and the next sweep, on any replica, resumes.
    if let Some(sweep) = settlement_sweep {
        sweep.abort();
    }

    // Lets internal calls in flight finish; connections take no new calls.
    internal_rpc_server.stop().await;

    // Lets an inbox pass finish its applies; an interrupted one is only
    // retried, since cursors advance after each apply.
    stripe_inbox_stop.cancel();
    if tokio::time::timeout(STRIPE_INBOX_DRAIN_TIMEOUT, stripe_inbox_tasks.wait())
        .await
        .is_err()
    {
        tracing::warn!(
            timeout_seconds = STRIPE_INBOX_DRAIN_TIMEOUT.as_secs(),
            "timed out waiting for the stripe inbox worker to finish"
        );
    }

    // Lets a computer worker pass in progress finish and record it.
    computer_workers_stop.cancel();
    if tokio::time::timeout(COMPUTER_WORKERS_DRAIN_TIMEOUT, computer_workers.wait())
        .await
        .is_err()
    {
        tracing::warn!(
            timeout_seconds = COMPUTER_WORKERS_DRAIN_TIMEOUT.as_secs(),
            "timed out waiting for the computer workers to finish"
        );
    }

    // Lets a sweep in progress finish: its reminders are already counted as
    // sent, so abandoning the batch would drop them.
    invite_reminders_stop.cancel();
    if tokio::time::timeout(INVITE_REMINDER_DRAIN_TIMEOUT, invite_reminders.wait())
        .await
        .is_err()
    {
        tracing::warn!(
            timeout_seconds = INVITE_REMINDER_DRAIN_TIMEOUT.as_secs(),
            "timed out waiting for the team invite reminder sweep to finish"
        );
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

    server_result
}

/// The internal gRPC API's port, beside the HTTP API's.
const INTERNAL_RPC_PORT: u16 = 8445;
/// How long internal calls in flight may run on at shutdown. A team-agent
/// removal (deadline 120 s) can outlast it; every removal step is
/// idempotent, so the caller sees an error and removing again finishes it.
const INTERNAL_RPC_DRAIN_TIMEOUT: Duration = Duration::from_secs(30);
/// How long a caller's connection lives before the server asks it to
/// reconnect. Callers reach this service through a layer-4 NLB, which
/// balances connections, not calls: a caller multiplexes every call on one
/// long-lived HTTP/2 connection, so without an age it stays pinned to one
/// task through scale-outs and deploys. Half an hour re-spreads callers
/// across tasks and makes them present re-issued certificates, at the cost
/// of one reconnect per caller per half hour.
const INTERNAL_RPC_MAX_CONNECTION_AGE: Duration = Duration::from_secs(30 * 60);

/// The internal gRPC API, served on its own port until [`Self::stop`].
struct InternalRpcServer {
    tasks: TaskTracker,
    stop: CancellationToken,
    /// Keeps the certificate expiry gauge reporting for the process's life.
    _certificate_expiry: macro_rpc::tls::CertificateExpiry,
}

impl InternalRpcServer {
    /// Serve `rpc` on `port` with mTLS under the internal CA. A certificate,
    /// key or CA bundle that does not parse, or a port already taken, fails
    /// startup.
    async fn start<Github, Billing, Payments>(
        credentials: &authentication_service_rpc::client::InternalRpcCredentials,
        rpc: Arc<crate::rpc::AuthRpc<Github, Billing, Payments>>,
        team_agents: Arc<crate::api::context::TeamAgentsServiceType>,
        port: u16,
    ) -> anyhow::Result<Self>
    where
        Github: crate::rpc::GithubAccounts,
        Billing: crate::rpc::Settlement,
        Payments: crate::rpc::SubscriptionPeriods,
    {
        let certificate_expiry =
            macro_rpc::tls::report_certificate_expiry(&credentials.certificate_pem)
                .context("INTERNAL_RPC_CERTIFICATE is not a readable certificate")?;
        let tls = macro_rpc::tls::server_config(
            &credentials.ca_bundle_pem,
            &credentials.certificate_pem,
            &credentials.private_key_pem,
        )
        .context("INTERNAL_RPC_CERTIFICATE, INTERNAL_RPC_PRIVATE_KEY and INTERNAL_RPC_CA_BUNDLE do not make a TLS configuration")?;
        let settings = macro_rpc::server::ServerSettings {
            max_connection_age: Some(INTERNAL_RPC_MAX_CONNECTION_AGE),
            // Leave the longest in-flight call its full deadline after GOAWAY.
            max_connection_age_grace: authentication_service_rpc::client::AGENT_REMOVAL_TIMEOUT,
            ..Default::default()
        };
        let server = authentication_service_rpc::server::add_services(
            macro_rpc::server::ServerBuilder::new(settings),
            rpc.clone(),
            rpc.clone(),
            rpc,
        );
        let server = authentication_service_rpc::server::add_team_agent_operations(
            server,
            Arc::new(crate::rpc::team_agents::TeamAgentRpc(team_agents)),
        )
        .build()
        .await
        .context("failed to build the internal gRPC server")?;
        let listener = tokio::net::TcpListener::bind(("0.0.0.0", port))
            .await
            .with_context(|| format!("failed to bind the internal gRPC port {port}"))?;
        tracing::info!(port, "internal gRPC API listening");

        let tasks = TaskTracker::new();
        let stop = CancellationToken::new();
        tasks.spawn(server.serve_tls(listener, Arc::new(tls), tasks.clone(), stop.clone()));
        tasks.close();
        Ok(Self {
            tasks,
            stop,
            _certificate_expiry: certificate_expiry,
        })
    }

    /// Stop accepting, and wait (bounded) for the calls in flight.
    async fn stop(self) {
        self.stop.cancel();
        if tokio::time::timeout(INTERNAL_RPC_DRAIN_TIMEOUT, self.tasks.wait())
            .await
            .is_err()
        {
            tracing::warn!(
                timeout_seconds = INTERNAL_RPC_DRAIN_TIMEOUT.as_secs(),
                "timed out waiting for internal gRPC calls to finish"
            );
        }
    }
}

const EVENT_BROKER_DRAIN_TIMEOUT: Duration = Duration::from_secs(10);
const INVITE_REMINDER_DRAIN_TIMEOUT: Duration = Duration::from_secs(10);
const COMPUTER_WORKERS_DRAIN_TIMEOUT: Duration = Duration::from_secs(30);
const STRIPE_INBOX_DRAIN_TIMEOUT: Duration = Duration::from_secs(30);
/// Stripe reads per replica for the inbox: its 20 req/s share of the live
/// limit, over up to ten replicas.
const STRIPE_INBOX_READS_PER_SECOND: u32 = 2;
/// Stripe reads for the daily audit, which one replica runs.
const STRIPE_AUDIT_READS_PER_SECOND: u32 = 5;
const MICROSOFT_GRANT_CLEANUP_INTERVAL: Duration = Duration::from_secs(5 * 60);
const IDENTITY_LINK_RELEASE_INTERVAL: Duration = Duration::from_secs(5 * 60);
/// PostHog's US ingestion origin, used when `POSTHOG_HOST` is unset.
const DEFAULT_POSTHOG_HOST: &str = "https://us.i.posthog.com";

// SAFETY: this is not a secret value
const IOS_DEVELOPMENT_TEAM_ID: &str = "TY74Q77JBD";
// SAFETY: this is not a secret value
const IOS_APP_BUNDLE_ID: &str = "com.macro.app.prod";

/// How often the computer workers (reservation confirm, agent take-back) run.
const COMPUTER_WORKER_TICK: std::time::Duration = std::time::Duration::from_secs(10);

async fn run_computer_agent_effects(
    service: Arc<crate::api::context::ComputerServiceType>,
    team_agents: Arc<crate::api::context::TeamAgentsServiceType>,
    stop: CancellationToken,
) {
    let mut interval = tokio::time::interval(COMPUTER_WORKER_TICK);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            () = stop.cancelled() => return,
            _ = interval.tick() => {}
        }
        match service.run_agent_effects(team_agents.as_ref()).await {
            Ok(_) => {}
            Err(error) if error.is_storage_unavailable() => {
                tracing::warn!("computer storage unavailable; agent effects pass skipped");
            }
            Err(error) => {
                tracing::error!(error = ?error, "computer agent effects pass failed");
            }
        }
    }
}

async fn run_computer_reservation_confirm(
    service: Arc<crate::api::context::ComputerServiceType>,
    stop: CancellationToken,
) {
    let mut interval = tokio::time::interval(COMPUTER_WORKER_TICK);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            () = stop.cancelled() => return,
            _ = interval.tick() => {}
        }
        match service.confirm_reservations().await {
            Ok(_) => {}
            // A busy pool is not a failure; the next tick tries again.
            Err(error) if error.is_storage_unavailable() => {
                tracing::warn!("computer storage unavailable; reservation confirm pass skipped");
            }
            Err(error) => {
                tracing::error!(error = ?error, "computer reservation confirm pass failed");
            }
        }
    }
}
