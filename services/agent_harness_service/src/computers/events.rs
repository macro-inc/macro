//! An agent teammate's computer reading the server-side events that woke
//! it (`crates/ai/teammates/teammate_events`), as the agent itself (its API key):
//!
//! - `GET /computers/agents/me/events?after=<seq>&wait=<seconds>`: up to
//!   100 events after `after` (the last ack when absent), oldest first. With
//!   nothing new it waits up to `wait` seconds (at most 30) for one.
//! - `POST /computers/agents/me/events/ack` `{"seq": <seq>}`: every event
//!   up to `seq` is handled.

#[cfg(test)]
mod test;

use std::sync::Arc;
use std::time::Duration;

use axum::extract::{FromRef, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use macro_authorization_core::ports::MacroAuthorizationService;
use macro_authorization_inbound::{MacroAuthorizationExtractor, MacroAuthorizationState, UserOnly};
use serde::{Deserialize, Serialize};
use teammate_events_core::error::TeammateEventError;
use teammate_events_core::models::LoggedEvent;
use teammate_events_core::service::TeammateEventReads;
use utoipa::{IntoParams, ToSchema};

/// The routes' state.
pub struct EventsState<Events, Auth> {
    events: Arc<Events>,
    authorization_state: MacroAuthorizationState<Auth>,
}

impl<Events, Auth> Clone for EventsState<Events, Auth> {
    fn clone(&self) -> Self {
        Self {
            events: Arc::clone(&self.events),
            authorization_state: self.authorization_state.clone(),
        }
    }
}

impl<Events, Auth> FromRef<EventsState<Events, Auth>> for MacroAuthorizationState<Auth> {
    fn from_ref(state: &EventsState<Events, Auth>) -> Self {
        state.authorization_state.clone()
    }
}

/// The routes over `events`.
pub fn router<Events: TeammateEventReads, Auth: MacroAuthorizationService>(
    events: Arc<Events>,
    authorization_state: MacroAuthorizationState<Auth>,
) -> Router {
    Router::new()
        .route(
            "/computers/agents/me/events",
            get(list_teammate_events_handler::<Events, Auth>),
        )
        .route(
            "/computers/agents/me/events/ack",
            post(ack_teammate_events_handler::<Events, Auth>),
        )
        .with_state(EventsState {
            events,
            authorization_state,
        })
}

/// Where to read from, and how long to wait.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListTeammateEventsQuery {
    /// Read events after this seq; after the last ack when absent.
    pub after: Option<u64>,
    /// Seconds to wait for an event when there is none yet; at most 30, 0
    /// when absent.
    pub wait: Option<u64>,
}

/// A page of the agent's events.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct TeammateEventPage {
    /// At most 100, oldest first; empty when none came within the wait.
    pub events: Vec<LoggedEvent>,
}

/// The last event handled.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AckTeammateEventsRequest {
    /// Every event up to this seq is handled.
    pub seq: u64,
}

/// The agent's cursor after the ack.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TeammateEventsAcked {
    /// Every event up to this seq is acked; an older ack never lowers it.
    pub acked_seq: u64,
}

fn failure(error: TeammateEventError) -> Response {
    let status = match &error {
        TeammateEventError::AckBeyondLog { .. } => StatusCode::CONFLICT,
        TeammateEventError::Internal(_) => {
            tracing::error!(error = ?error, "teammate event log failed");
            StatusCode::INTERNAL_SERVER_ERROR
        }
    };
    (
        status,
        Json(serde_json::json!({ "message": error.to_string() })),
    )
        .into_response()
}

/// Read this agent teammate's server events after a seq, waiting for one
/// when there is none yet.
#[utoipa::path(
    get,
    tag = "computers",
    operation_id = "list_teammate_events",
    path = "/computers/agents/me/events",
    params(ListTeammateEventsQuery),
    responses(
        (status = 200, body = TeammateEventPage),
        (status = 401, description = "Not signed in"),
        (status = 500, description = "Storage failed"),
    )
)]
pub async fn list_teammate_events_handler<
    Events: TeammateEventReads,
    Auth: MacroAuthorizationService,
>(
    State(state): State<EventsState<Events, Auth>>,
    caller: MacroAuthorizationExtractor<Auth, UserOnly>,
    Query(query): Query<ListTeammateEventsQuery>,
) -> Response {
    let agent = caller.authorization.macro_user_id.clone();
    let wait = Duration::from_secs(query.wait.unwrap_or(0));
    match state.events.list(&agent, query.after, wait).await {
        Ok(events) => Json(TeammateEventPage { events }).into_response(),
        Err(error) => failure(error),
    }
}

/// Ack this agent teammate's server events up to a seq.
#[utoipa::path(
    post,
    tag = "computers",
    operation_id = "ack_teammate_events",
    path = "/computers/agents/me/events/ack",
    request_body = AckTeammateEventsRequest,
    responses(
        (status = 200, body = TeammateEventsAcked),
        (status = 401, description = "Not signed in"),
        (status = 409, description = "The seq was never issued"),
        (status = 500, description = "Storage failed"),
    )
)]
pub async fn ack_teammate_events_handler<
    Events: TeammateEventReads,
    Auth: MacroAuthorizationService,
>(
    State(state): State<EventsState<Events, Auth>>,
    caller: MacroAuthorizationExtractor<Auth, UserOnly>,
    Json(request): Json<AckTeammateEventsRequest>,
) -> Response {
    let agent = caller.authorization.macro_user_id.clone();
    match state.events.ack(&agent, request.seq).await {
        Ok(acked_seq) => Json(TeammateEventsAcked { acked_seq }).into_response(),
        Err(error) => failure(error),
    }
}
