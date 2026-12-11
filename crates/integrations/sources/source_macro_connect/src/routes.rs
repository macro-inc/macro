//! The connector's routes on Macro's services, mounted outside
//! authentication by the composition's `vendor_routes()`:
//!
//! - `POST /connectors/events`: the connector's pushed grant events,
//!   Security Event Tokens delivered per RFC 8935. Each is a JWS verified
//!   against the connector's keys, fetched from its `/jwks.json`.
//! - `GET /connectors/jwks.json`: the public keys Macro signs with as the
//!   connector's OAuth client, which the connector reads as Macro's
//!   `jwks_uri`. Public members only.

use crate::client_jwks::ClientJwks;
use crate::events::{EventRefusal, ReceiveEvents};
use axum::{
    Json, Router,
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::Serialize;
use std::sync::Arc;

#[cfg(test)]
mod test;

/// The events route's path, registered with the connector as Macro's event
/// endpoint.
pub const CONNECTOR_EVENTS_PATH: &str = "/connectors/events";

/// The key set route's path, registered with the connector as Macro's
/// `jwks_uri`.
pub const CLIENT_JWKS_PATH: &str = "/connectors/jwks.json";

/// A SET's media type (RFC 8417 §2.3).
const SET_CONTENT_TYPE: &str = "application/secevent+jwt";

/// How long the connector and caches may keep the key set.
const CACHE_CONTROL: &str = "public, max-age=300";

/// Both routes: grant events applied by `events` (none where the connector
/// isn't configured), and the key set `jwks` (`None`, as on a local stack,
/// answers 404).
pub fn vendor_routes<E, Global>(events: Option<E>, jwks: Option<ClientJwks>) -> Router<Global>
where
    E: ReceiveEvents,
    Global: Clone + Send + Sync + 'static,
{
    let router = client_jwks_router(jwks);
    match events {
        Some(events) => router.merge(events_router(events)),
        None => router,
    }
}

/// The events route over `events`.
pub fn events_router<E, Global>(events: E) -> Router<Global>
where
    E: ReceiveEvents,
    Global: Clone + Send + Sync + 'static,
{
    Router::new()
        .route(CONNECTOR_EVENTS_PATH, post(receive::<E>))
        .with_state(Arc::new(events))
}

/// The key set route over `jwks`.
pub fn client_jwks_router<Global>(jwks: Option<ClientJwks>) -> Router<Global>
where
    Global: Clone + Send + Sync + 'static,
{
    Router::new()
        .route(CLIENT_JWKS_PATH, get(client_jwks))
        .with_state(jwks.map(Arc::new))
}

/// RFC 8935 §2.3's error body.
#[derive(Serialize)]
struct SetErrorBody {
    err: &'static str,
    description: &'static str,
}

fn refused(err: &'static str, description: &'static str) -> Response {
    (
        StatusCode::BAD_REQUEST,
        Json(SetErrorBody { err, description }),
    )
        .into_response()
}

/// 202 once the event is applied; 400 with RFC 8935's error for one that
/// does not verify; 500 when applying failed, so the connector delivers it
/// again.
#[tracing::instrument(name = "connector.events_route", skip_all, fields(outcome = tracing::field::Empty))]
async fn receive<E: ReceiveEvents>(
    State(events): State<Arc<E>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let span = tracing::Span::current();
    let is_set = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.trim().eq_ignore_ascii_case(SET_CONTENT_TYPE));
    if !is_set {
        span.record("outcome", "not_a_set");
        return refused("invalid_request", "the body is not a SET");
    }
    match events.receive(&body).await {
        Ok(()) => {
            span.record("outcome", "accepted");
            StatusCode::ACCEPTED.into_response()
        }
        Err(EventRefusal::Invalid { code }) => {
            span.record("outcome", code);
            tracing::info!(err = code, "refused a connector event");
            refused(code, "the SET did not verify")
        }
        Err(EventRefusal::Failed(error)) => {
            span.record("outcome", "failed");
            tracing::error!(error = ?error, "could not apply a connector event");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

#[tracing::instrument(name = "connector.client_jwks_route", skip_all, fields(keys = tracing::field::Empty))]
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
