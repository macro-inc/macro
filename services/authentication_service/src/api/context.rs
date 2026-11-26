use std::sync::Arc;

use analytics_client::AnalyticsClient;
use axum::extract::FromRef;
use channels::{
    domain::{
        service::ChannelServiceImpl,
        side_effects::{ChannelSideEffectService, SpawnedChannelEventDispatcher},
    },
    outbound::{
        connection_gateway_realtime::ConnectionGatewayChannelRealtimePublisher,
        contacts_dispatcher::ContactsChannelDispatcher,
        notification_sender::NotificationChannelSender,
        pg_channel_reference_share_permissions::PgChannelReferenceSharePermissions,
        pg_channels_repo::PgChannelsRepo, pg_side_effect_context::PgChannelSideEffectContext,
    },
};
use contacts::{
    domain::{list_writes::ListWritesGate, service::SqsContactsIngress},
    outbound::ingress::SqsContactsQueue,
};

/// The contacts ingress whose list-aware messages wait for `contacts-list-writes`.
pub(crate) type GatedContactsIngress = ListWritesGate<
    SqsContactsIngress<SqsContactsQueue>,
    feature_flags::outbound::posthog::PostHogFeatureFlags,
>;
use entity_access::domain::service::EntityAccessServiceImpl;
use entity_access::outbound::PgAccessRepository;
use foreign_entity::domain::service::ForeignEntityServiceImpl;
use foreign_entity::outbound::pg_foreign_entity_repo::PgForeignEntityRepo;
use github::domain::service::GithubLinkServiceImpl;
use github::outbound::github_auth_client::GithubAuthImpl;
use github::outbound::github_oauth_client::GithubOauthImpl;
use github::outbound::pg_github_repo::PgGithubRepo;
use github_pull_requests::{
    domain::service::GithubPullRequestServiceImpl,
    outbound::pg_github_pull_request_repo::PgGithubPullRequestRepo,
};
use gtm_invite::{
    domain::service::GtmInviteServiceImpl, outbound::pg_gtm_invite_repo::PgGtmInviteRepo,
};
use loops_client::LoopsClient;
use macro_auth::{InternalApiKey, middleware::decode_jwt::JwtValidationArgs};
use macro_authorization::{
    MacroAuthJwtValidator, MacroAuthorizationServiceImpl, MacroAuthorizationState,
};
use macro_cache_client::MacroCache;
use macro_env::Environment;
use macro_env_var::env_var;
use macro_event_broker::{KafkaEventPublisher, MacroEventBrokerService};
use native_app_service::{domain::service::NativeAppServiceImpl, outbound::DefaultBundleFetcher};
use notification::outbound::queue::SqsQueue;
use notification::{
    domain::service::SqsNotificationIngress, outbound::rate_limit::RedisRateLimitAdapter,
};
use rate_limit::domain::service::RateLimitServiceImpl;
use referral::{domain::service::ReferralServiceImpl, outbound::pg_referral_repo::PgReferralRepo};
use remote_env_var::LocalOrRemoteSecret;
use roles_and_permissions::{
    domain::service::UserRolesAndPermissionsServiceImpl, outbound::pgpool::MacroDB,
};
use sqlx::PgPool;
use system_status::{
    domain::service::SystemStatusServiceImpl,
    outbound::{
        connection_gateway_broadcaster::ConnectionGatewayStatusBroadcaster,
        pg_system_status_repo::PgSystemStatusRepo,
    },
};
use tokio_util::task::TaskTracker;
use user_language::{
    domain::service::UserLanguageServiceImpl, outbound::pg_user_language_repo::PgUserLanguageRepo,
};

use crate::account_link_state::AccountLinkStateKey;
use crate::domain::microsoft::MicrosoftAuth;
use crate::service::signup_policy::SignupPolicy;
use cursor_api_key::cipher::CursorApiKeyCipher;

pub(crate) type NotificationIngressType = SqsNotificationIngress<SqsQueue>;
pub(crate) type AuthenticationEventBroker =
    MacroEventBrokerService<KafkaEventPublisher, TaskTracker>;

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
pub(crate) type AiBillingServiceType = ai_billing::domain::BillingServiceImpl<
    ai_billing::outbound::RolesTeamsEntitlementSource<
        UserRolesAndPermissionsServiceImpl<MacroDB>,
        teams::outbound::team_repo::TeamRepositoryImpl,
    >,
    ai_billing::outbound::PgUsageReader,
    ai_billing::outbound::PgBillingRepo,
    ai_billing::outbound::StripePaymentGateway,
>;

pub(crate) type StripePlanGatewayType = crate::outbound::subscription_plan::StripePlanGateway<
    teams::outbound::customer_repo::CustomerRepositoryImpl,
    teams::outbound::team_repo::TeamRepositoryImpl,
>;

pub(crate) type SubscriptionStatusServiceType =
    crate::service::subscription_status::SubscriptionStatusService<
        ai_billing::outbound::RolesTeamsEntitlementSource<
            UserRolesAndPermissionsServiceImpl<MacroDB>,
            teams::outbound::team_repo::TeamRepositoryImpl,
        >,
        StripePlanGatewayType,
    >;

pub(crate) type DomainNoticeServiceType = teams::domain::domain_notice::DomainNoticeServiceImpl<
    teams::outbound::colleague_directory::ContactsColleagueDirectory<
        contacts::domain::list_reads::FlaggedContactReads<
            contacts::domain::service::ContactsDomainService<
                contacts::outbound::repository::DbContactsRepository,
                Option<contacts::outbound::gateway::ConnectionGatewayNotifier>,
            >,
            contacts::outbound::repository::DbContactsRepository,
            feature_flags::outbound::posthog::PostHogFeatureFlags,
        >,
    >,
    teams::domain::join_announcement::JoinAnnouncementServiceImpl<
        teams::outbound::join_announcement_repo::JoinAnnouncementRepositoryImpl,
        NotificationIngressType,
    >,
>;

pub(crate) type TeamsServiceType = teams::domain::team_service::TeamServiceImpl<
    teams::outbound::team_repo::TeamRepositoryImpl,
    teams::outbound::customer_repo::CustomerRepositoryImpl,
    ChannelServiceType,
    UserRolesAndPermissionsServiceImpl<MacroDB>,
    NotificationIngressType,
    teams::outbound::crm_enqueuer::SqsCrmEnqueuer,
    teams::outbound::team_crm_settings_repo::TeamCrmSettingsRepositoryImpl,
    teams::outbound::team_analytics::AnalyticsClientTeamAnalytics,
    teams::outbound::contacts_enqueuer::ContactsIngressEnqueuer<GatedContactsIngress>,
    AuthenticationEventBroker,
    AiBillingServiceType,
    crate::outbound::team_owned_entity_cleanup::TeamOwnedEntityCleanupAdapter<
        bots::outbound::pg_bots_repo::PgBotsRepo,
        entity_registry::EntityRegistryServiceImpl<entity_registry::PgEntityRegistryRepository>,
    >,
>;

pub(crate) type RateLimiter = RateLimitServiceImpl<RedisRateLimitAdapter<redis::Client>>;

pub(crate) type InviteRewardsType = crate::outbound::invite_rewards::BillingInviteRewards<
    ai_billing::outbound::RolesTeamsEntitlementSource<
        UserRolesAndPermissionsServiceImpl<MacroDB>,
        teams::outbound::team_repo::TeamRepositoryImpl,
    >,
    ai_billing::outbound::PgCreditGrantRepo,
    ai_billing::outbound::PgCreditGrantRepo,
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
pub(crate) type ComputerServiceType = hosted_runtimes::domain::service::ComputerService<
    hosted_runtimes::outbound::pg::PgComputerRepo,
    crate::outbound::paid_plan::TeamPaidPlan<TeamsServiceType>,
    hosted_runtimes::domain::service::SystemClock,
    hosted_runtimes::outbound::pg::PgComputerRepo,
>;

/// The authentication service's Stripe inbox consumers.
pub(crate) type StripeConsumersType = crate::outbound::stripe_consumers::StripeConsumers<
    UserRolesAndPermissionsServiceImpl<MacroDB>,
    TeamsServiceType,
    AiBillingServiceType,
    GtmInviteServiceType,
    stripe_inbox::outbound::pg::PgInbox,
    stripe_inbox::outbound::stripe_api::StripeApiReader,
>;

/// The Stripe event inbox the webhook stores into.
pub(crate) type StripeInboxType = stripe_inbox::domain::service::InboxService<
    stripe_inbox::outbound::pg::PgInbox,
    stripe_inbox::outbound::stripe_api::StripeApiReader,
    StripeConsumersType,
>;

/// Agent teammates on the team's Macro computers.
pub(crate) type TeamAgentsServiceType = team_agents::domain::service::TeamAgentServiceImpl<
    team_agents::outbound::pg_team_agents_repo::PgTeamAgentsRepo,
    team_agents::outbound::team_membership::TeamsMembership<TeamsServiceType>,
    team_agents::outbound::agent_api_keys::UserApiKeys<
        user_api_key::domain::service::UserApiKeyServiceImpl<
            user_api_key::outbound::pg_user_api_keys_repo::PgUserApiKeysRepo,
        >,
    >,
    team_agents::outbound::agent_git_repos::AgentGitRepos,
    team_agents::outbound::hosted_runtimes_computers::HostedRuntimesComputers<
        hosted_runtimes::outbound::pg::PgComputerRepo,
        crate::outbound::paid_plan::TeamPaidPlan<TeamsServiceType>,
        hosted_runtimes::domain::service::SystemClock,
        hosted_runtimes::outbound::pg::PgComputerRepo,
        hosted_runtimes::outbound::pg::PgComputerRepo,
    >,
    agent_credentials::rollout::PgAgentCreators,
    feature_flags::outbound::posthog::PostHogFeatureFlags,
    team_agents::outbound::setup_notices::IngressSetupNotices<
        NotificationIngressType,
        team_agents::outbound::pg_team_agents_repo::PgTeamAgentsRepo,
    >,
    crate::outbound::agent_mailboxes::EmailServiceAgentMailboxes,
    crate::outbound::agent_connections::CognitionAgentConnections,
>;

/// What team admins see of an agent teammate: its mail and costs.
pub(crate) type TeamAgentOversightType = team_agents::domain::oversight::AgentOversight<
    team_agents::outbound::pg_team_agents_repo::PgTeamAgentsRepo,
    feature_flags::outbound::posthog::PostHogFeatureFlags,
    team_agents::outbound::email_service_mail::EmailServiceMailReader,
    team_agents::outbound::billing_model_costs::BillingAgentModelCosts<
        ai_billing::outbound::PgUsageReader,
    >,
>;

/// An agent teammate's read of its own costs.
pub(crate) type TeamAgentOwnCostsType = team_agents::domain::own_costs::AgentOwnCosts<
    team_agents::outbound::pg_team_agents_repo::PgTeamAgentsRepo,
    agent_credentials::rollout::PgAgentCreators,
    feature_flags::outbound::posthog::PostHogFeatureFlags,
    team_agents::outbound::billing_model_costs::BillingAgentModelCosts<
        ai_billing::outbound::PgUsageReader,
    >,
>;

/// An agent teammate's read of its owner's time zone.
pub(crate) type TeamAgentOwnerTimeZoneType =
    team_agents::domain::owner_time_zone::AgentOwnerTimeZones<
        team_agents::outbound::pg_team_agents_repo::PgTeamAgentsRepo,
        team_agents::outbound::team_membership::TeamsMembership<TeamsServiceType>,
        agent_credentials::rollout::PgAgentCreators,
        feature_flags::outbound::posthog::PostHogFeatureFlags,
        team_agents::outbound::calendar_time_zones::CalendarTimeZones<
            calendar_events::domain::service::CalendarService<
                calendar_events::outbound::pg::PgCalendarRepository,
            >,
        >,
    >;

pub(crate) type FavoritesServiceType = favorites::domain::service::FavoritesServiceImpl<
    favorites::outbound::pg_favorites_repo::PgFavoritesRepo,
>;

pub(crate) type AuthorizationService = MacroAuthorizationServiceImpl<MacroAuthJwtValidator>;

pub(crate) type AgentApiKeysType = agent_api_keys::domain::AgentKeyService<
    agent_api_keys::outbound::PgAgentKeyRepo,
    agent_api_keys::outbound::KmsAgentKeyCipher<cursor_api_key::cipher::AwsKmsCiphertexts>,
    agent_api_keys::outbound::EntitlementKeyPlans<
        ai_billing::outbound::RolesTeamsEntitlementSource<
            UserRolesAndPermissionsServiceImpl<MacroDB>,
            teams::outbound::team_repo::TeamRepositoryImpl,
        >,
    >,
>;

pub(crate) type BotsServiceType = bots::domain::service::BotServiceImpl<
    bots::outbound::pg_bots_repo::PgBotsRepo,
    AuthenticationEventBroker,
    harnesses::domain::service::HarnessServiceImpl<
        harnesses::outbound::pg_harness_repo::PgHarnessRepo,
        hosted_runtimes::outbound::pg::PgComputerAgents,
    >,
>;

#[derive(Clone, FromRef)]
pub(crate) struct ApiContext {
    pub db: PgPool,
    pub inbox_connections:
        Arc<email::domain::inbox_entitlement::InboxConnectionService<email::outbound::EmailPgRepo>>,
    pub github_link_service: Arc<GithubLinkServiceType>,
    pub auth_client: Arc<fusionauth::FusionAuthClient>,
    pub microsoft_auth: Option<Arc<dyn MicrosoftAuth>>,
    /// Encrypts users' Cursor API keys.
    pub cursor_api_key_cipher: Arc<dyn CursorApiKeyCipher>,
    /// Agents' own Anthropic and OpenAI API keys.
    pub agent_api_keys: Arc<AgentApiKeysType>,
    /// Who may change an agent, for its API key.
    pub bots: Arc<BotsServiceType>,
    /// Owner-bound Codex OAuth lifecycle and cloud target settings.
    pub codex_connection: Option<Arc<dyn codex_connection::domain::ConnectionService>>,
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
            onboarding::outbound::pg_onboarding_repo::PgOnboardingRepo,
            GatedContactsIngress,
        >,
    >,
    pub email_service_client: Arc<email::outbound::EmailServiceHttpClient>,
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
    pub channel_messages: Arc<dyn messages::domain::api::MessageCommands>,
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
            agent_mailbox::outbound::pg::PgAgentMailboxRepository,
        >,
    >,
    /// AI allowances, credits, and overage
    pub ai_billing_service: Arc<AiBillingServiceType>,
    pub ai_payment_gateway: Arc<ai_billing::outbound::StripePaymentGateway>,
    /// User-specific availability for the IMAP provider in the inbox chooser.
    pub email_connection_flags: Option<feature_flags::outbound::posthog::PostHogFeatureFlags>,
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
