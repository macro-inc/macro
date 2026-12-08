use entity_access_core::service::EntityAccessServiceImpl;
use entity_access_outbound::PgAccessRepository;
use notification_core::service::SqsNotificationIngress;
use notification_outbound::queue::SqsQueue;
use {
    macro_authorization_core::service::MacroAuthorizationServiceImpl,
    macro_authorization_outbound::MacroAuthJwtValidator,
};

use properties_core::PropertiesServiceImpl;
use properties_inbound::axum_router::PropertiesRouterState;

/// The concrete notification ingress service type.
type NotificationIngressType = SqsNotificationIngress<SqsQueue>;

/// Type alias for the entity access service.
pub type EntityAccessServiceType = EntityAccessServiceImpl<PgAccessRepository>;

/// Type alias for the request authorization service.
pub type AuthorizationServiceType = MacroAuthorizationServiceImpl<MacroAuthJwtValidator>;

/// Type alias for the properties service implementation used throughout the service.
pub type PropertiesService = PropertiesServiceImpl<
    properties_outbound::properties_pg_repo::PropertiesPgRepo,
    properties_outbound::permission_service::PermissionServiceImpl<EntityAccessServiceType>,
    properties_outbound::notification_service::NotificationServiceImpl<NotificationIngressType>,
>;

/// Minimal state required by properties handlers.
pub type PropertiesHandlerState =
    PropertiesRouterState<PropertiesService, EntityAccessServiceType, AuthorizationServiceType>;
