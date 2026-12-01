//! `GET /brain/computer/events` and `POST /brain/computer/events/ack`: an
//! agent teammate pulls what happened to its computer (a person took over
//! its screen, or handed it back) with its own Macro API key.
//!
//! The events are `computer_screen`'s agent notices. A poll claims the
//! agent's pending ones (waiting up to `wait_ms` for a lease change when
//! there are none) and the agent acknowledges the ids it handled; one never
//! acknowledged comes back once its claim runs out
//! (`computer_screen::domain::service::NOTICE_CLAIMED_FOR`), so delivery is
//! at least once and the agent dedupes by id.
//!
//! Authenticated with the brain key and the `enable-agent-teammates` check,
//! but never held by [`crate::anthropic_gateway::brain::HeldBrains`]: the
//! take-over is what the agent is here to learn about.

use std::sync::Arc;
use std::time::Duration;

use axum::{
    Json, Router,
    body::Bytes,
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use axum_extra::headers::{Authorization, HeaderMapExt, authorization::Bearer};
use computer_screen::domain::models::AgentNotice;
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;
use tracing::{Instrument as _, Span, field::Empty};
use uuid::Uuid;

use crate::anthropic_gateway::brain::{
    BrainAuthenticator, BrainCaller, BrainLookupError, BrainRollout,
};
use crate::computers::screen::Screens;

#[cfg(test)]
mod test;

/// How long a poll waits for an event when the caller names no `wait_ms`.
pub(crate) const DEFAULT_WAIT: Duration = Duration::from_millis(25_000);
/// The longest wait a poll may ask for.
pub(crate) const MAX_WAIT: Duration = Duration::from_millis(30_000);
/// The most ids one acknowledgement may carry.
pub(crate) const MAX_ACK_IDS: usize = 100;
/// Largest acknowledgement body: [`MAX_ACK_IDS`] uuids with room to spare.
const MAX_ACK_BYTES: usize = 16 * 1024;

/// The event routes' state.
pub(crate) struct ComputerEvents {
    /// The brain key check, not wrapped by `HeldBrains`.
    brains: Arc<dyn BrainAuthenticator>,
    rollout: BrainRollout,
    screens: Arc<Screens>,
    /// Ends waiting polls at once.
    shutdown: CancellationToken,
}

impl ComputerEvents {
    pub(crate) fn new(
        brains: Arc<dyn BrainAuthenticator>,
        rollout: BrainRollout,
        screens: Arc<Screens>,
        shutdown: CancellationToken,
    ) -> Self {
        Self {
            brains,
            rollout,
            screens,
            shutdown,
        }
    }
}

/// The event routes, merged into the egress gateway router.
pub(crate) fn router(events: ComputerEvents) -> Router {
    Router::new()
        .route("/brain/computer/events", get(poll))
        .route("/brain/computer/events/ack", post(ack))
        .with_state(Arc::new(events))
        .layer(
            macro_tower_layers::MacroRequestIdAndTracingLayer::new(Duration::from_millis(200))
                .into_inner(),
        )
}

#[derive(Deserialize)]
struct PollQuery {
    wait_ms: Option<u64>,
}

/// One event as the agent reads it: the notice's id, the same on every
/// delivery, the trace of the take-over or hand-back that recorded it (for
/// the agent's span to join), and the notice.
#[derive(Debug, Serialize)]
struct Event {
    id: Uuid,
    #[serde(skip_serializing_if = "Option::is_none")]
    traceparent: Option<String>,
    event: AgentNotice,
}

#[derive(Debug, Serialize)]
struct Events {
    events: Vec<Event>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AckRequest {
    ids: Vec<Uuid>,
}

/// Why a request was turned away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Refusal {
    /// No key, or not a live agent's.
    Unauthenticated,
    /// Agent teammates are off for it.
    Forbidden,
    /// The query or body is malformed.
    Invalid,
    /// A lookup or the database failed.
    Unavailable,
}

impl Refusal {
    fn status(self) -> StatusCode {
        match self {
            Self::Unauthenticated => StatusCode::UNAUTHORIZED,
            Self::Forbidden => StatusCode::FORBIDDEN,
            Self::Invalid => StatusCode::BAD_REQUEST,
            Self::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
        }
    }

    fn outcome(self) -> &'static str {
        match self {
            Self::Unauthenticated => "unauthenticated",
            Self::Forbidden => "agent_teammates_off",
            Self::Invalid => "invalid_request",
            Self::Unavailable => "unavailable",
        }
    }

    /// Records the refusal on `span` and answers it.
    fn respond(self, span: &Span) -> Response {
        let status = self.status();
        span.record("computer_events.outcome", self.outcome());
        span.record("http.response.status_code", i64::from(status.as_u16()));
        if status.is_server_error() {
            span.record("otel.status_code", "ERROR");
        }
        (
            status,
            Json(serde_json::json!({ "error": { "type": self.outcome() } })),
        )
            .into_response()
    }
}

impl ComputerEvents {
    /// The agent behind the bearer key, if agent teammates are on for it.
    async fn authorize(&self, headers: &HeaderMap, span: &Span) -> Result<BrainCaller, Refusal> {
        let bearer = headers
            .typed_get::<Authorization<Bearer>>()
            .ok_or(Refusal::Unauthenticated)?;
        let brain = self
            .brains
            .authenticate(bearer.token())
            .await
            .map_err(|error| match error {
                // Never held: the authenticator here isn't `HeldBrains`.
                BrainLookupError::Held { .. } => Refusal::Unavailable,
                BrainLookupError::Failed(report) => {
                    tracing::error!(error = ?report, "could not authenticate a brain");
                    Refusal::Unavailable
                }
            })?
            .ok_or(Refusal::Unauthenticated)?;
        span.record(
            "agent.user.id",
            agent_credentials::telemetry_id(brain.user_id.as_ref()),
        );
        span.record("agent.team.id", tracing::field::display(brain.team_id));
        if !self.rollout.enabled(&brain.user_id).await {
            return Err(Refusal::Forbidden);
        }
        Ok(brain)
    }
}

async fn poll(
    State(events): State<Arc<ComputerEvents>>,
    headers: HeaderMap,
    query: Result<Query<PollQuery>, axum::extract::rejection::QueryRejection>,
) -> Response {
    let span = tracing::info_span!(
        "computer_events.claim",
        agent.user.id = Empty,
        agent.team.id = Empty,
        computer_events.wait_ms = Empty,
        computer_events.waited = Empty,
        computer_events.count = Empty,
        computer_events.outcome = Empty,
        http.response.status_code = Empty,
        otel.status_code = Empty,
    );
    async {
        let wait = match query {
            Ok(Query(PollQuery { wait_ms: None })) => DEFAULT_WAIT,
            Ok(Query(PollQuery {
                wait_ms: Some(wait_ms),
            })) if Duration::from_millis(wait_ms) <= MAX_WAIT => Duration::from_millis(wait_ms),
            _ => return Refusal::Invalid.respond(&span),
        };
        span.record(
            "computer_events.wait_ms",
            u64::try_from(wait.as_millis()).unwrap_or(u64::MAX),
        );
        let agent = match events.authorize(&headers, &span).await {
            Ok(brain) => brain.user_id,
            Err(refusal) => return refusal.respond(&span),
        };
        let waited = match events
            .screens
            .wait_for_notices(&agent, wait, events.shutdown.cancelled())
            .await
        {
            Ok(waited) => waited,
            Err(error) => {
                tracing::error!(error = ?error, "could not claim the agent's computer events");
                return Refusal::Unavailable.respond(&span);
            }
        };
        span.record("computer_events.waited", waited.waited);
        span.record("computer_events.count", waited.notices.len());
        span.record(
            "computer_events.outcome",
            if waited.notices.is_empty() {
                "none"
            } else {
                "claimed"
            },
        );
        span.record("http.response.status_code", 200_i64);
        Json(Events {
            events: waited
                .notices
                .into_iter()
                .map(|pending| Event {
                    id: pending.claim.id,
                    traceparent: pending.traceparent,
                    event: pending.notice,
                })
                .collect(),
        })
        .into_response()
    }
    .instrument(span.clone())
    .await
}

async fn ack(
    State(events): State<Arc<ComputerEvents>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let span = tracing::info_span!(
        "computer_events.ack",
        agent.user.id = Empty,
        agent.team.id = Empty,
        computer_events.count = Empty,
        computer_events.deleted = Empty,
        computer_events.outcome = Empty,
        http.response.status_code = Empty,
        otel.status_code = Empty,
    );
    async {
        let agent = match events.authorize(&headers, &span).await {
            Ok(brain) => brain.user_id,
            Err(refusal) => return refusal.respond(&span),
        };
        let ids = match parse_ack(&body) {
            Some(ids) => ids,
            None => return Refusal::Invalid.respond(&span),
        };
        span.record("computer_events.count", ids.len());
        let deleted = match events.screens.notices_acknowledged(&agent, &ids).await {
            Ok(deleted) => deleted,
            Err(error) => {
                tracing::error!(error = ?error, "could not acknowledge the agent's computer events");
                return Refusal::Unavailable.respond(&span);
            }
        };
        span.record("computer_events.deleted", deleted);
        span.record("computer_events.outcome", "acknowledged");
        span.record("http.response.status_code", 204_i64);
        StatusCode::NO_CONTENT.into_response()
    }
    .instrument(span.clone())
    .await
}

/// The ids of an acknowledgement, deduplicated; `None` when the body isn't
/// `{"ids":[…]}` with at most [`MAX_ACK_IDS`] uuids.
fn parse_ack(body: &[u8]) -> Option<Vec<Uuid>> {
    if body.len() > MAX_ACK_BYTES {
        return None;
    }
    let AckRequest { mut ids } = serde_json::from_slice(body).ok()?;
    if ids.len() > MAX_ACK_IDS {
        return None;
    }
    ids.sort_unstable();
    ids.dedup();
    Some(ids)
}
