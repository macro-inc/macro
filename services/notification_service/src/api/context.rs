use crate::config::Config;
use axum::extract::FromRef;
use macro_auth::InternalApiKey;
use sqlx::PgPool;
use std::sync::Arc;
use {
    macro_authorization_core::service::MacroAuthorizationServiceImpl,
    macro_authorization_inbound::MacroAuthorizationState,
    macro_authorization_outbound::MacroAuthJwtValidator,
};

pub(crate) type AuthorizationService = MacroAuthorizationServiceImpl<MacroAuthJwtValidator>;
pub(crate) type ItemPreferences =
    notification_core::item_preferences::ItemNotificationPreferenceService<
        notification_outbound::item_preferences::PgItemNotificationPreferenceRepository,
    >;
pub(crate) type SectionSettings =
    notification_core::section_settings::SectionNotificationSettingsService<
        notification_outbound::section_settings::PgSectionNotificationSettingsRepository,
    >;
pub(crate) type ChannelSettings =
    notification_core::channel_settings::ChannelNotificationSettingsService<
        notification_outbound::channel_settings::PgChannelNotificationSettingsRepository,
    >;
pub(crate) type OptOut =
    notification_core::opt_out::OptOutService<notification_outbound::opt_out::PgOptOutRepository>;
pub(crate) type AgentSessionSettings =
    notification_core::agent_session_settings::AgentSessionNotificationSettingsService<
        notification_outbound::agent_session_settings::PgAgentSessionNotificationSettingsRepository,
        crate::ping::outbound::entity_access::EntityAccessLinks<
            entity_access_core::service::EntityAccessServiceImpl<
                entity_access_outbound::PgAccessRepository,
            >,
        >,
    >;

#[derive(Clone, FromRef)]
pub struct ApiContext {
    /// Signed invocation validation and propagation.
    pub correlation: agent_correlation_inbound::CorrelationState,
    pub item_preferences: ItemPreferences,
    pub channel_settings: ChannelSettings,
    pub section_settings: SectionSettings,
    pub(crate) agent_session_settings: AgentSessionSettings,
    pub(crate) opt_out: OptOut,
    pub db: PgPool,
    pub sns_client: Arc<sns_client::SNS>,
    pub config: Arc<Config>,
    pub authorization_state: MacroAuthorizationState<AuthorizationService>,
    pub internal_api_key: InternalApiKey,
}
