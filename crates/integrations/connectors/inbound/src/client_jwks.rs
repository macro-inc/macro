//! `GET /connectors/jwks.json`: the public keys Macro signs with as the
//! connector service's OAuth client, which the connector reads as Macro's
//! `jwks_uri`. Public and unauthenticated: public members only.

use axum::{
    Json, Router,
    extract::State,
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use connectors_core::models::ClientJwks;
use std::sync::Arc;

#[cfg(test)]
mod test;

/// The route's path, registered with the connector as Macro's `jwks_uri`.
pub const CLIENT_JWKS_PATH: &str = "/connectors/jwks.json";

/// How long the connector and caches may keep the set.
const CACHE_CONTROL: &str = "public, max-age=300";

/// The key set route over `jwks`; `None` (no keys configured to publish,
/// as on a local stack) answers 404. Mount outside authentication.
pub fn client_jwks_router<Global>(jwks: Option<ClientJwks>) -> Router<Global>
where
    Global: Send + Sync,
{
    Router::new()
        .route(CLIENT_JWKS_PATH, get(client_jwks))
        .with_state(jwks.map(Arc::new))
}

#[tracing::instrument(skip_all, fields(keys = tracing::field::Empty))]
async fn client_jwks(State(jwks): State<Option<Arc<ClientJwks>>>) -> Response {
    match jwks {
        Some(jwks) => {
            tracing::Span::current().record("keys", jwks.keys.len());
            (
                [(header::CACHE_CONTROL, CACHE_CONTROL)],
                Json(jwks.as_ref().clone()),
            )
                .into_response()
        }
        None => StatusCode::NOT_FOUND.into_response(),
    }
}
