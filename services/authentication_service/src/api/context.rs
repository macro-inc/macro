use std::sync::Arc;

use analytics_client::AnalyticsClient;
use axum::extract::FromRef;
use channels_outbound::{
    connection_gateway_realtime::ConnectionGatewayChannelRealtimePublisher,
    contacts_dispatcher::ContactsChannelDispatcher, notification_sender::NotificationChannelSender,
    pg_channel_reference_share_permissions::PgChannelReferenceSharePermissions,
    pg_channels_repo::PgChannelsRepo, pg_side_effect_context::PgChannelSideEffectContext,
};
use {
    channels_core::service::ChannelServiceImpl,
    channels_core::side_effects::ChannelSideEffectService,
    channels_core::side_effects::SpawnedChannelEventDispatcher,
};
use {
    contacts_core::list_writes::ListWritesGate, contacts_core::service::SqsContactsIngress,
    contacts_outbound::ingress::SqsContactsQueue,
};

/// The contacts ingress whose list-aware messages wait for `contacts-list-writes`.
pub(crate) type GatedContactsIngress = ListWritesGate<
    SqsContactsIngress<SqsContactsQueue>,
    feature_flags_outbound::posthog::PostHogFeatureFlags,
>;
use entity_access_core::service::EntityAccessServiceImpl;
use entity_access_outbound::PgAccessRepository;
use foreign_entity_core::service::ForeignEntityServiceImpl;
use foreign_entity_outbound::pg_foreign_entity_repo::PgForeignEntityRepo;
use github_core::service::GithubLinkServiceImpl;
use github_outbound::github_auth_client::GithubAuthImpl;
use github_outbound::github_oauth_client::GithubOauthImpl;
use github_outbound::pg_github_repo::PgGithubRepo;
use loops_client::LoopsClient;
use macro_auth::{InternalApiKey, middleware::decode_jwt::JwtValidationArgs};
use macro_cache_client::MacroCache;
use macro_env::Environment;
use macro_env_var::env_var;
use notification_core::service::SqsNotificationIngress;
use notification_outbound::queue::SqsQueue;
use notification_outbound::rate_limit::RedisRateLimitAdapter;
use rate_limit_core::service::RateLimitServiceImpl;
use remote_env_var::LocalOrRemoteSecret;
use sqlx::PgPool;
use {
    github_pull_requests_core::service::GithubPullRequestServiceImpl,
    github_pull_requests_outbound::pg_github_pull_request_repo::PgGithubPullRequestRepo,
};
use {
    gtm_invite_core::service::GtmInviteServiceImpl,
    gtm_invite_outbound::pg_gtm_invite_repo::PgGtmInviteRepo,
};
use {
    macro_authorization_core::service::MacroAuthorizationServiceImpl,
    macro_authorization_inbound::MacroAuthorizationState,
    macro_authorization_outbound::MacroAuthJwtValidator,
};
use {
    macro_event_broker_core::MacroEventBrokerService,
    macro_event_broker_outbound::kafka_event_publisher::KafkaEventPublisher,
};
use {
    native_app_service_core::service::NativeAppServiceImpl,
    native_app_service_outbound::DefaultBundleFetcher,
};
use {
    referral_core::service::ReferralServiceImpl,
    referral_outbound::pg_referral_repo::PgReferralRepo,
};
use {
    roles_and_permissions_core::service::UserRolesAndPermissionsServiceImpl,
    roles_and_permissions_outbound::pgpool::MacroDB,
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

use crate::account_link_state::AccountLinkStateKey;
use crate::domain::microsoft::MicrosoftAuth;
use crate::service::signup_policy::SignupPolicy;
use cursor_api_key::cipher::CursorApiKeyCipher;

pub(crate) type NotificationIngressType = SqsNotificationIngress<SqsQueue>;
pub(crate) type AuthenticationEventBroker = MacroEventBrokerService<
    KafkaEventPublisher,
    macro_event_broker_outbound::spawner::TrackedSpawner,
>;

pub(crate) type ChannelServiceType = ChannelServiceImpl<
    PgChannelsRepo,
    SpawnedChannelEventDispatcher<
        ChannelSideEffectService<
            PgChannelSideEffectContext,
            ConnectionGatewayChannelRealtimePublisher,
            NotificationChannelSender<NotificationIngressType>,
            ContactsChannelDispatcher<GatedContactsIngress>,
            AuthenticationEventBroker,
        >,
    >,
    PgChannelReferenceSharePermissions<EntityAccessServiceType>,
>;

/// The AI billing service: plan allowances, prepaid credits, and overage,
/// resolved through roles + teams and collected through Stripe.
pub(crate) type AiBillingServiceType = ai_billing_core::BillingServiceImpl<
    ai_billing_outbound::RolesTeamsEntitlementSource<
        UserRolesAndPermissionsServiceImpl<MacroDB>,
        teams_outbound::team_repo::TeamRepositoryImpl,
    >,
    ai_billing_outbound::PgUsageReader,
    ai_billing_outbound::PgBillingRepo,
    ai_billing_outbound::StripePaymentGateway,
>;

pub(crate) type StripePlanGatewayType = crate::outbound::subscription_plan::StripePlanGateway<
    teams_outbound::customer_repo::CustomerRepositoryImpl,
    teams_outbound::team_repo::TeamRepositoryImpl,
>;

pub(crate) type SubscriptionStatusServiceType =
    crate::service::subscription_status::SubscriptionStatusService<
        ai_billing_outbound::RolesTeamsEntitlementSource<
            UserRolesAndPermissionsServiceImpl<MacroDB>,
            teams_outbound::team_repo::TeamRepositoryImpl,
        >,
        StripePlanGatewayType,
    >;

pub(crate) type DomainNoticeServiceType = teams_core::domain_notice::DomainNoticeServiceImpl<
    teams_outbound::colleague_directory::ContactsColleagueDirectory<
        contacts_core::list_reads::FlaggedContactReads<
            contacts_core::service::ContactsDomainService<
                contacts_outbound::repository::DbContactsRepository,
                Option<contacts_outbound::gateway::ConnectionGatewayNotifier>,
            >,
            contacts_outbound::repository::DbContactsRepository,
            feature_flags_outbound::posthog::PostHogFeatureFlags,
        >,
    >,
    teams_core::join_announcement::JoinAnnouncementServiceImpl<
        teams_outbound::join_announcement_repo::JoinAnnouncementRepositoryImpl,
        NotificationIngressType,
    >,
>;

pub(crate) type TeamsServiceType = teams_outbound::sdk::TeamServiceImpl<
    teams_outbound::team_repo::TeamRepositoryImpl,
    teams_outbound::customer_repo::CustomerRepositoryImpl,
    crate::outbound::team_channels::ChannelServiceTeamChannels<ChannelServiceType>,
    UserRolesAndPermissionsServiceImpl<MacroDB>,
    NotificationIngressType,
    teams_outbound::crm_enqueuer::SqsCrmEnqueuer,
    teams_outbound::team_crm_settings_repo::TeamCrmSettingsRepositoryImpl,
    teams_outbound::team_analytics::AnalyticsClientTeamAnalytics,
    teams_outbound::contacts_enqueuer::ContactsIngressEnqueuer<GatedContactsIngress>,
    AuthenticationEventBroker,
    teams_outbound::billing_seats::BillingOpenSeatRelease<AiBillingServiceType>,
    crate::outbound::team_owned_entity_cleanup::TeamOwnedEntityCleanupAdapter<
        bots_outbound::pg_bots_repo::PgBotsRepo,
        entity_registry_core::EntityRegistryServiceImpl<
            entity_registry_outbound::pg_entity_registry_repo::PgEntityRegistryRepository,
        >,
    >,
>;

pub(crate) type RateLimiter = RateLimitServiceImpl<RedisRateLimitAdapter<redis::Client>>;

pub(crate) type InviteRewardsType = crate::outbound::invite_rewards::BillingInviteRewards<
    ai_billing_outbound::RolesTeamsEntitlementSource<
        UserRolesAndPermissionsServiceImpl<MacroDB>,
        teams_outbound::team_repo::TeamRepositoryImpl,
    >,
    ai_billing_outbound::PgCreditGrantRepo,
    ai_billing_outbound::PgCreditGrantRepo,
>;

pub(crate) type ReferralServiceType =
    ReferralServiceImpl<PgReferralRepo, InviteRewardsType, Arc<SqsNotificationIngress<SqsQueue>>>;

pub(crate) type GtmInviteServiceType = GtmInviteServiceImpl<PgGtmInviteRepo>;

pub(crate) type UserLanguageServiceType = UserLanguageServiceImpl<PgUserLanguageRepo>;
pub(crate) type SystemStatusServiceType =
    SystemStatusServiceImpl<PgSystemStatusRepo, ConnectionGatewayStatusBroadcaster>;

pub(crate) type GithubLinkServiceType = GithubLinkServiceImpl<
    PgGithubRepo,
    GithubOauthImpl,
    GithubAuthImpl,
    GithubPullRequestServiceImpl<
        ForeignEntityServiceImpl<PgForeignEntityRepo>,
        PgGithubPullRequestRepo,
    >,
>;

pub(crate) type EntityAccessServiceType = EntityAccessServiceImpl<PgAccessRepository>;

/// Gives paying teams Macro computers and manages them.
pub(crate) type ComputerServiceType = hosted_runtimes_core::service::ComputerService<
    hosted_runtimes_outbound::pg::PgComputerRepo,
    crate::outbound::paid_plan::TeamPaidPlan<TeamsServiceType>,
    hosted_runtimes_core::service::SystemClock,
    hosted_runtimes_outbound::pg::PgComputerRepo,
>;

/// The authentication service's Stripe inbox consumers.
pub(crate) type StripeConsumersType = crate::outbound::stripe_consumers::StripeConsumers<
    UserRolesAndPermissionsServiceImpl<MacroDB>,
    TeamsServiceType,
    AiBillingServiceType,
    GtmInviteServiceType,
    stripe_inbox_outbound::pg::PgInbox,
    stripe_inbox_outbound::stripe_api::StripeApiReader,
>;

/// The Stripe event inbox the webhook stores into.
pub(crate) type StripeInboxType = stripe_inbox_outbound::sdk::service::InboxService<
    stripe_inbox_outbound::pg::PgInbox,
    stripe_inbox_outbound::stripe_api::StripeApiReader,
    StripeConsumersType,
>;

/// Agent teammates on the team's Macro computers.
pub(crate) type TeamAgentsServiceType = team_agents_core::service::TeamAgentServiceImpl<
    team_agents_outbound::pg_team_agents_repo::PgTeamAgentsRepo,
    team_agents_outbound::team_membership::TeamsMembership<TeamsServiceType>,
    team_agents_outbound::agent_api_keys::UserApiKeys<
        user_api_key_core::service::UserApiKeyServiceImpl<
            user_api_key_outbound::pg_user_api_keys_repo::PgUserApiKeysRepo,
        >,
    >,
    team_agents_outbound::agent_git_repos::AgentGitRepos,
    team_agents_outbound::hosted_runtimes_computers::HostedRuntimesComputers<
        hosted_runtimes_outbound::pg::PgComputerRepo,
        crate::outbound::paid_plan::TeamPaidPlan<TeamsServiceType>,
        hosted_runtimes_core::service::SystemClock,
        hosted_runtimes_outbound::pg::PgComputerRepo,
        hosted_runtimes_outbound::pg::PgComputerRepo,
    >,
    agent_credentials::rollout::PgAgentCreators,
    feature_flags_outbound::posthog::PostHogFeatureFlags,
    team_agents_outbound::setup_notices::IngressSetupNotices<
        NotificationIngressType,
        team_agents_outbound::pg_team_agents_repo::PgTeamAgentsRepo,
    >,
    crate::outbound::agent_mailboxes::EmailServiceAgentMailboxes,
    crate::outbound::agent_connections::CognitionAgentConnections,
>;

/// What team admins see of an agent teammate: its mail and costs.
pub(crate) type TeamAgentOversightType = team_agents_core::oversight::AgentOversight<
    team_agents_outbound::pg_team_agents_repo::PgTeamAgentsRepo,
    feature_flags_outbound::posthog::PostHogFeatureFlags,
    team_agents_outbound::email_service_mail::EmailServiceMailReader,
    team_agents_outbound::billing_model_costs::BillingAgentModelCosts<
        ai_billing_outbound::PgUsageReader,
    >,
>;

/// An agent teammate's read of its own costs.
pub(crate) type TeamAgentOwnCostsType = team_agents_core::own_costs::AgentOwnCosts<
    team_agents_outbound::pg_team_agents_repo::PgTeamAgentsRepo,
    agent_credentials::rollout::PgAgentCreators,
    feature_flags_outbound::posthog::PostHogFeatureFlags,
    team_agents_outbound::billing_model_costs::BillingAgentModelCosts<
        ai_billing_outbound::PgUsageReader,
    >,
>;

/// An agent teammate's read of its owner's time zone.
pub(crate) type TeamAgentOwnerTimeZoneType =
    team_agents_core::owner_time_zone::AgentOwnerTimeZones<
        team_agents_outbound::pg_team_agents_repo::PgTeamAgentsRepo,
        team_agents_outbound::team_membership::TeamsMembership<TeamsServiceType>,
        agent_credentials::rollout::PgAgentCreators,
        feature_flags_outbound::posthog::PostHogFeatureFlags,
        team_agents_outbound::calendar_time_zones::CalendarTimeZones<
            calendar_events_core::service::CalendarService<
                calendar_events_outbound::pg::PgCalendarRepository,
            >,
        >,
    >;

pub(crate) type FavoritesServiceType = favorites_core::service::FavoritesServiceImpl<
    favorites_outbound::pg_favorites_repo::PgFavoritesRepo,
>;

pub(crate) type AuthorizationService = MacroAuthorizationServiceImpl<MacroAuthJwtValidator>;

pub(crate) type AgentApiKeysType = agent_api_keys_core::AgentKeyService<
    agent_api_keys_outbound::PgAgentKeyRepo,
    agent_api_keys_outbound::KmsAgentKeyCipher<macro_kms::AwsKms>,
    agent_api_keys_outbound::EntitlementKeyPlans<
        ai_billing_outbound::RolesTeamsEntitlementSource<
            UserRolesAndPermissionsServiceImpl<MacroDB>,
            teams_outbound::team_repo::TeamRepositoryImpl,
        >,
    >,
>;

pub(crate) type FavoritesServiceType = favorites_core::service::FavoritesServiceImpl<
    favorites_outbound::pg_favorites_repo::PgFavoritesRepo,
>;

pub(crate) type AuthorizationService = MacroAuthorizationServiceImpl<MacroAuthJwtValidator>;

pub(crate) type AgentApiKeysType = agent_api_keys_core::AgentKeyService<
    agent_api_keys_outbound::PgAgentKeyRepo,
    agent_api_keys_outbound::KmsAgentKeyCipher<cursor_api_key::cipher::AwsKmsCiphertexts>,
    agent_api_keys_outbound::EntitlementKeyPlans<
        ai_billing_outbound::RolesTeamsEntitlementSource<
            UserRolesAndPermissionsServiceImpl<MacroDB>,
            teams_outbound::team_repo::TeamRepositoryImpl,
        >,
    >,
>;

pub(crate) type BotsServiceType = bots_core::service::BotServiceImpl<
    bots_outbound::pg_bots_repo::PgBotsRepo,
    AuthenticationEventBroker,
    harnesses_core::service::HarnessServiceImpl<
        harnesses_outbound::pg_harness_repo::PgHarnessRepo,
        hosted_runtimes_outbound::pg::PgComputerAgents,
    >,
>;

#[derive(Clone, FromRef)]
pub(crate) struct ApiContext {
    pub db: PgPool,
    pub inbox_connections:
        Arc<email_core::inbox_entitlement::InboxConnectionService<email_outbound::EmailPgRepo>>,
    pub github_link_service: Arc<GithubLinkServiceType>,
    pub auth_client: Arc<fusionauth::FusionAuthClient>,
    pub microsoft_auth: Option<Arc<dyn MicrosoftAuth>>,
    /// Encrypts users' Cursor API keys.
    pub cursor_api_key_cipher: Arc<CursorApiKeyCipher<macro_kms::AwsKms>>,
    /// Agents' own Anthropic and OpenAI API keys.
    pub agent_api_keys: Arc<AgentApiKeysType>,
    /// Who may change an agent, for its API key.
    pub bots: Arc<BotsServiceType>,
    /// Owner-bound Codex OAuth lifecycle and cloud target settings.
    pub codex_connection: Option<Arc<dyn codex_connection_core::ConnectionService>>,
    pub macro_cache_client: Arc<MacroCache>,
    pub stripe_client: Arc<stripe::Client>,
    pub subscription_status: Arc<SubscriptionStatusServiceType>,
    pub subscription_plan:
        Arc<crate::service::subscription_plan::PlanService<StripePlanGatewayType>>,
    pub subscription_checkout: Arc<
        crate::service::subscription_checkout::CheckoutService<
            crate::outbound::subscription_checkout::StripeCheckoutGateway<GtmInviteServiceType>,
        >,
    >,
    pub document_storage_service_client:
        Arc<document_storage_service_client::DocumentStorageServiceClient>,
    pub static_file_service_client: Arc<static_file_service_client::StaticFileServiceClient>,
    /// Browser-facing base URL of static files, which profile pictures use.
    pub static_file_public_url: String,
    pub user_deletion: Arc<
        crate::outbound::user_deletion::UserDeletionAdapter<
            TeamsServiceType,
            onboarding_outbound::pg_onboarding_repo::PgOnboardingRepo,
            GatedContactsIngress,
        >,
    >,
    pub email_service_client: Arc<email_outbound::EmailServiceHttpClient>,
    pub ses_client: Arc<ses_client::Ses>,
    pub notification_ingress_service: Arc<NotificationIngressType>,
    pub sqs_client: Arc<sqs_client::SQS>,
    pub environment: Environment,
    pub signup_policy: Arc<SignupPolicy>,
    pub jwt_args: JwtValidationArgs,
    pub authorization_state: MacroAuthorizationState<AuthorizationService>,
    pub token_context: MacroApiTokenContext,
    pub internal_api_key: InternalApiKey,
    pub stripe_webhook_secret: LocalOrRemoteSecret<StripeWebhookSecretKey>,
    pub user_roles_and_permissions_service: Arc<UserRolesAndPermissionsServiceImpl<MacroDB>>, // Note: since FromRef doesn't support generics we have to specify the concrete types here
    pub teams_service: Arc<TeamsServiceType>,
    pub domain_notice_service: Arc<DomainNoticeServiceType>,
    pub channel_service: Arc<ChannelServiceType>,
    pub channel_messages: Arc<dyn messages_core::api::MessageCommands>,
    pub favorites_service: Arc<FavoritesServiceType>,
    pub entity_access_service: Arc<EntityAccessServiceType>,
    pub native_app_service: Arc<NativeAppServiceImpl<DefaultBundleFetcher>>,
    pub analytics_client: Arc<AnalyticsClient>,
    pub loops_client: Arc<LoopsClient>,
    pub referral_service: Arc<ReferralServiceType>,
    pub gtm_invite_service: Arc<GtmInviteServiceType>,
    pub user_language_service: Arc<UserLanguageServiceType>,
    pub system_status_service: Arc<SystemStatusServiceType>,
    pub rate_limit_service: RateLimiter,
    /// Publishes user profile events such as `user.picture_changed`.
    pub event_broker: AuthenticationEventBroker,
    /// The stripe price ids for each paid plan's seat
    pub stripe_prices: crate::api::user::stripe::StripePrices,
    /// Gives paying teams Macro computers and manages them.
    pub computer_service: Arc<ComputerServiceType>,
    /// Stores verified Stripe events for the inbox's consumers to apply.
    pub stripe_inbox: Arc<StripeInboxType>,
    /// Invites and removes agent teammates, and issues their enrollments.
    pub team_agents_service: Arc<TeamAgentsServiceType>,
    /// Team admins' read-only view of an agent teammate's mail and costs.
    pub team_agent_oversight: Arc<TeamAgentOversightType>,
    /// An agent teammate's read of its own costs.
    pub team_agent_own_costs: Arc<TeamAgentOwnCostsType>,
    /// An agent teammate's read of its owner's time zone.
    pub team_agent_owner_time_zone: Arc<TeamAgentOwnerTimeZoneType>,
    /// The address shown beside each account's name: an agent teammate's
    /// mailbox address, never its placeholder.
    pub shown_emails: Arc<
        crate::domain::shown_emails::ShownEmails<
            agent_mailbox_outbound::pg::PgAgentMailboxRepository,
        >,
    >,
    /// AI allowances, credits, and overage
    pub ai_billing_service: Arc<AiBillingServiceType>,
    pub ai_payment_gateway: Arc<ai_billing_outbound::StripePaymentGateway>,
    /// User-specific availability for the IMAP provider in the inbox chooser.
    pub email_connection_flags: Option<feature_flags_outbound::posthog::PostHogFeatureFlags>,
    /// Whether Gmail link consent requests the Google Calendar scope.
    pub calendar_scope_enabled: bool,
    /// Google's OAuth authorization endpoint, where a Gmail link sends the browser.
    pub google_authorization_url: url::Url,
    /// Signs and verifies the `state` on account-link OAuth round trips.
    pub account_link_state_key: AccountLinkStateKey,
}

env_var! {
    #[derive(Clone)]
    pub struct StripeWebhookSecretKey;
}

env_var! {
    #[derive(Clone)]
    pub struct MacroApiTokenIssuer;
}
env_var! {
    #[derive(Clone)]
    pub struct MacroApiTokenPrivateSecretKey;
}

env_var! {
    #[derive(Clone)]
    pub struct MacroApiTokenExpirySeconds;
}

#[derive(Clone)]
pub struct MacroApiTokenContext {
    /// The issuer of the macro-api-token
    pub issuer: MacroApiTokenIssuer,
    /// The macro api token private key used to sign macro-api tokens
    pub macro_api_token_private_key: LocalOrRemoteSecret<MacroApiTokenPrivateSecretKey>,
    /// The token expiry duration in seconds
    pub expiry_seconds: usize,
}

#[derive(Clone)]
pub struct TokenContext {
    /// The access token
    pub access_token: String,
    /// The refresh token
    pub refresh_token: String,
}
