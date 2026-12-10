use std::sync::Arc;

use {
    calendar_events_core::mutations::CalendarMutationServiceImpl,
    calendar_events_core::service::CalendarService,
    calendar_events_outbound::google::GoogleCalendarClient,
    calendar_events_outbound::pg::PgCalendarRepository,
};
use {
    macro_authorization_core::service::MacroAuthorizationServiceImpl,
    macro_authorization_inbound::MacroAuthorizationState,
    macro_authorization_outbound::MacroAuthJwtValidator,
};

use crate::calendar_backfill::CalendarEventBroker;
use crate::calendar_backfill_adapters::RedisCalendarRequestGate;
use crate::calendar_tokens::CalendarTokenProviderAdapter;
use crate::config::Config;
use calendar_events_outbound::gateway_refresh::GatewayCalendarRefresh;

/// JWT-validating authorization service used by the mutation routes.
pub type AuthorizationService = MacroAuthorizationServiceImpl<MacroAuthJwtValidator>;
/// Calendar grant/watch service backing the push webhook.
pub type CalendarGrantService = CalendarService<PgCalendarRepository, CalendarEventBroker>;
/// Team-sharing policy service with viewer refresh notifications.
pub type CalendarTeamSvc = calendar_events_core::team::CalendarTeamServiceImpl<
    calendar_events_outbound::pg_team::PgCalendarTeamRepository,
    GatewayCalendarRefresh,
>;
/// Booking policy backed by calendar services and the team directory.
pub type SchedulingService = calendar_scheduling_core::service::Service<
    calendar_scheduling_outbound::postgres::PostgresRepository,
    calendar_scheduling_outbound::macro_services::MacroCalendars<
        CalendarGrantService,
        CalendarMutationSvc,
        calendar_scheduling_outbound::meeting_links::HttpMeetingLinks,
    >,
    calendar_scheduling_outbound::macro_services::MacroDirectory<
        teams_outbound::team_repo::TeamRepositoryImpl,
    >,
>;
/// User-initiated calendar mutation service.
pub type CalendarMutationSvc = CalendarMutationServiceImpl<
    PgCalendarRepository,
    calendar_events_core::providers::CalendarProviders<
        GoogleCalendarClient<RedisCalendarRequestGate>,
        email_api_client_outbound::OutlookApiClientRepository,
    >,
    CalendarTokenProviderAdapter,
    CalendarEventBroker,
    GatewayCalendarRefresh,
>;

/// Shared HTTP application state for the calendar service.
#[derive(Clone)]
pub struct ApiContext {
    /// Signed invocation validation and propagation.
    pub correlation: agent_correlation_inbound::CorrelationState,
    /// Resolved service configuration.
    pub config: Arc<Config>,
    /// Authorization state for authenticated mutation routes.
    pub authorization_state: MacroAuthorizationState<AuthorizationService>,
    /// Calendar grant/watch service backing the push webhook.
    pub calendar_service: Arc<CalendarGrantService>,
    /// User-initiated calendar mutation service.
    pub calendar_mutation_service: Arc<CalendarMutationSvc>,
    /// Read-only team-sharing preferences and personal availability inclusion.
    pub calendar_team_service: Arc<CalendarTeamSvc>,
    /// Personal and team scheduling service.
    pub scheduling_service: Arc<SchedulingService>,
    /// Meeting-link client minting the Macro calls new events carry.
    pub meeting_links: Arc<calendar_scheduling_outbound::meeting_links::HttpMeetingLinks>,
}
