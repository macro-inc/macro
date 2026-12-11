use crate::context::{ApiContext, AppState, AuthorizationService};
use axum::{Router, extract::FromRef, routing::get};
#[allow(unused_imports)]
pub use connection_gateway_models::{
    BatchSendMessageBody, BatchSendUniqueMessagesBody, SendMessageBody,
};
use macro_authorization_inbound::{MacroAuthorizationState, require_internal};
use utoipa::OpenApi;
use utoipa_swagger_ui::SwaggerUi;

mod connection;
mod entities;
mod health;
mod message;
pub(crate) mod swagger;

#[cfg(test)]
mod test;

const GATEWAY_PATH_PREFIX: &str = "/connection-gateway";
const GATEWAY_PATH_PREFIX_SLASH: &str = "/connection-gateway/";

pub fn router(state: AppState) -> Router {
    let inner = Router::new()
        .merge(connection::router())
        .merge(internal_routes(state.authorization_state.clone()))
        .merge(health::router())
        .with_state(state.clone());
    mount_at_root_and_prefix(inner)
        .merge(
            Router::new()
                .route(GATEWAY_PATH_PREFIX_SLASH, get(connection::ws_handler))
                .with_state(state),
        )
        .merge(swagger_ui())
}

/// The routes only our services call. `require_internal` refuses any other
/// caller, and a wrong method, before a route runs. Each tree takes the layer
/// before it is nested: a layered router merged in would also guard the
/// service's 404 for every other path.
pub(crate) fn internal_routes<S>(
    authorization: MacroAuthorizationState<AuthorizationService>,
) -> Router<S>
where
    AppState: FromRef<S>,
    ApiContext: FromRef<S>,
    MacroAuthorizationState<AuthorizationService>: FromRef<S>,
    S: Send + Sync + Clone + 'static,
{
    Router::new()
        .nest(
            "/message",
            message::router().layer(require_internal(authorization.clone())),
        )
        .nest(
            "/track",
            entities::router().layer(require_internal(authorization)),
        )
}

pub(crate) fn swagger_ui() -> Router {
    Router::new()
        .merge(SwaggerUi::new("/docs").url("/api-doc/openapi.json", swagger::ApiDoc::openapi()))
        .merge(SwaggerUi::new(format!("{GATEWAY_PATH_PREFIX}/docs")).url(
            format!("{GATEWAY_PATH_PREFIX}/api-doc/openapi.json"),
            swagger::ApiDoc::openapi(),
        ))
}

pub(crate) fn mount_at_root_and_prefix(inner: Router) -> Router {
    Router::new()
        .merge(inner.clone())
        .nest(GATEWAY_PATH_PREFIX, inner)
}
