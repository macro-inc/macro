use axum::{
    Router,
    middleware::{from_extractor_with_state, from_fn_with_state},
    routing::post,
};
use macro_auth::middleware::decode_jwt::JwtValidationArgs;
use macro_authorization_inbound::{
    MacroAuthorizationExtractor, MacroAuthorizationState, UserOrInternal,
};
use {
    ::unfurl_core::ports::UnfurlFetcher, ::unfurl_core::service::UnfurlServiceImpl,
    ::unfurl_inbound::axum_router::UnfurlRouterState, ::unfurl_inbound::axum_router::unfurl_router,
};

use crate::api::context::{ApiContext, AuthorizationService};

pub mod get_unfurl;

/// Build the `/unfurl` subtree: hexified GET handler from the `unfurl` crate
/// plus the legacy `POST /bulk` handler living in this service.
///
/// Both fetch caller-named URLs from our own address, so both admit only a
/// signed-in user or one of our services acting for one. A URL carries
/// whatever its caller puts in it, so no scoped agent credential reaches
/// either, as at the image proxy.
pub fn router<F>(
    authorization_state: MacroAuthorizationState<AuthorizationService>,
    jwt_validation_args: JwtValidationArgs,
    unfurl_state: UnfurlRouterState<UnfurlServiceImpl<F>>,
) -> Router<ApiContext>
where
    F: UnfurlFetcher,
    anyhow::Error: From<F::Err>,
{
    Router::new()
        .route("/bulk", post(get_unfurl::get_bulk_unfurl_handler))
        .merge(unfurl_router(unfurl_state))
        .route_layer(from_extractor_with_state::<
            MacroAuthorizationExtractor<AuthorizationService, UserOrInternal>,
            _,
        >(authorization_state))
        .route_layer(from_fn_with_state(
            jwt_validation_args,
            agent_correlation_inbound::refuse_signed_scopes,
        ))
}
