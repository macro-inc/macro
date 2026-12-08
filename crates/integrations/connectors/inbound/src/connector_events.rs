//! `POST /connectors/events`: the connector service's pushed grant events,
//! Security Event Tokens delivered per RFC 8935. Unauthenticated: each event
//! is a JWS the service verifies against the connector's keys, fetched from its `/jwks.json`.

use axum::{
    Json, Router,
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::post,
};
use connectors_core::service::{ConnectorEventsService, EventRefusal};
use serde::Serialize;
use std::sync::Arc;

#[cfg(test)]
mod test;

/// The route's path, registered with the connector as Macro's event
/// endpoint.
pub const CONNECTOR_EVENTS_PATH: &str = "/connectors/events";

/// A SET's media type (RFC 8417 §2.3).
const SET_CONTENT_TYPE: &str = "application/secevent+jwt";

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

/// The events route over `events`. Mount outside authentication.
pub fn connector_events_router<E, Global>(events: E) -> Router<Global>
where
    E: ConnectorEventsService,
    Global: Send + Sync,
{
    Router::new()
        .route(CONNECTOR_EVENTS_PATH, post(receive::<E>))
        .with_state(Arc::new(events))
}

/// 202 once the event is applied; 400 with RFC 8935's error for one that
/// does not verify; 500 when applying failed, so the connector delivers it
/// again.
#[tracing::instrument(skip_all, fields(outcome = tracing::field::Empty))]
async fn receive<E: ConnectorEventsService>(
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
