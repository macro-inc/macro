//! Emergency broadcasts to agent teammates ([`teammate_broadcast`]).
//!
//! Staff routes, internal key only, acting for a configured sender
//! (`TEAMMATE_BROADCAST_SENDERS`):
//!
//! - `POST /internal/teammate-broadcasts` `{"kind": "notice"|"stop"|"resume",
//!   "text": "...", "targets": {"teams"?, "channels"?, "runtimeVersions"?}}`:
//!   sends it; answers the broadcast and how many teammates matched (201).
//! - `GET /internal/teammate-broadcasts/{id}`: the broadcast, with matched,
//!   delivered and acked counts and each teammate's receipt.
//!
//! Teammate routes, the agent's own Macro API key:
//!
//! - `POST /brain/broadcasts/pull` `{"wait_ms"?: 0..=25000}`: the agent's
//!   unacknowledged broadcasts in order, waiting up to `wait_ms` for one
//!   when there are none. At least once: anything not acked comes back.
//! - `POST /brain/broadcasts/ack` `{"ids": [...]}`: 204.
//!
//! Both teammate routes use the inner brain authenticator, never the
//! stopped or held one: a stopped teammate still reads its broadcasts, and
//! the resume that lets it work again.

use std::sync::Arc;
use std::time::Duration;

use axum::extract::{FromRef, Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use axum_extra::headers::{Authorization, HeaderMapExt, authorization::Bearer};
use macro_authorization::{
    MacroAuthorizationExtractor, MacroAuthorizationService, MacroAuthorizationState,
    UserOrInternal, UserOrInternalCaller,
};
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use sqlx::postgres::PgListener;
use teammate_broadcast::domain::models::{BroadcastError, Delivery, NewBroadcast};
use teammate_broadcast::domain::service::{Broadcasts, MAX_ACK_IDS};
use teammate_broadcast::outbound::pg::{PgBroadcastRepo, SENT_CHANNEL};
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;
use tracing::{Instrument as _, Span, field::Empty};
use uuid::Uuid;

use crate::anthropic_gateway::brain::{
    BrainAuthenticator, BrainLookupError, BrainRollout, StandingStops,
};

#[cfg(test)]
mod test;

/// Broadcasts on MacroDB.
pub(crate) type PgBroadcasts = Broadcasts<PgBroadcastRepo>;

/// How long a pull waits for a broadcast when the caller names no `wait_ms`.
const DEFAULT_WAIT: Duration = Duration::from_millis(25_000);
/// The longest wait a pull may ask for.
const MAX_WAIT: Duration = Duration::from_millis(25_000);
/// How long to wait before listening again after the connection drops.
const RECONNECT_DELAY: Duration = Duration::from_secs(5);
/// How often the unacknowledged deliveries are counted for the monitor.
const UNACKED_EVERY: Duration = Duration::from_secs(60);
/// A delivery older than this and still unacknowledged counts as unread.
const UNACKED_AFTER: chrono::Duration = chrono::Duration::minutes(5);

impl StandingStops for PgBroadcasts {
    fn stopped<'a>(
        &'a self,
        agent: &'a MacroUserIdStr<'static>,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<bool, rootcause::Report>> + Send + 'a>,
    > {
        Box::pin(async move {
            match self.standing_stop(agent.as_ref()).await {
                Ok(stop) => Ok(stop.is_some()),
                Err(error) => Err(rootcause::report!("{error:?}")),
            }
        })
    }
}

/// Wakes every waiting pull when a broadcast is sent (`NOTIFY
/// teammate_broadcast_sent`), until `shutdown`. A dropped connection
/// reconnects; a pull that missed a wake-up finds the broadcast on its next
/// poll.
pub(crate) async fn listen(pool: PgPool, sent: Arc<Notify>, shutdown: CancellationToken) {
    loop {
        let listened = tokio::select! {
            () = shutdown.cancelled() => return,
            listened = listen_once(&pool, &sent) => listened,
        };
        if let Err(error) = listened {
            tracing::warn!(error = ?error, "teammate broadcast listener dropped; reconnecting");
        }
        tokio::select! {
            () = shutdown.cancelled() => return,
            () = tokio::time::sleep(RECONNECT_DELAY) => {}
        }
    }
}

async fn listen_once(pool: &PgPool, sent: &Notify) -> Result<(), sqlx::Error> {
    let mut listener = PgListener::connect_with(pool).await?;
    listener.listen(SENT_CHANNEL).await?;
    loop {
        listener.recv().await?;
        sent.notify_waiters();
    }
}

/// Records `teammate_broadcast.unacked` every minute until `shutdown`.
pub(crate) async fn count_unacked(broadcasts: Arc<PgBroadcasts>, shutdown: CancellationToken) {
    let mut every = tokio::time::interval(UNACKED_EVERY);
    loop {
        tokio::select! {
            () = shutdown.cancelled() => return,
            _ = every.tick() => {}
        }
        if let Err(error) = broadcasts.record_unacked(UNACKED_AFTER).await {
            tracing::warn!(error = ?error, "could not count unacknowledged teammate broadcasts");
        }
    }
}

/// The JSON error every refusal answers with: `{"error": {"type": "..."}}`.
fn refused(span: &Span, status: StatusCode, kind: &'static str) -> Response {
    span.record("broadcast.outcome", kind);
    span.record("http.response.status_code", i64::from(status.as_u16()));
    if status.is_server_error() {
        span.record("otel.status_code", "ERROR");
    }
    (
        status,
        Json(serde_json::json!({ "error": { "type": kind } })),
    )
        .into_response()
}

fn storage_failed(span: &Span, error: &BroadcastError) -> Response {
    tracing::error!(error = ?error, "teammate broadcast storage failed");
    refused(span, StatusCode::SERVICE_UNAVAILABLE, "unavailable")
}

// ---- Staff routes ----

struct StaffState<Auth> {
    broadcasts: Arc<PgBroadcasts>,
    authorization: MacroAuthorizationState<Auth>,
}

impl<Auth> Clone for StaffState<Auth> {
    fn clone(&self) -> Self {
        Self {
            broadcasts: Arc::clone(&self.broadcasts),
            authorization: self.authorization.clone(),
        }
    }
}

impl<Auth> FromRef<StaffState<Auth>> for MacroAuthorizationState<Auth> {
    fn from_ref(state: &StaffState<Auth>) -> Self {
        state.authorization.clone()
    }
}

/// The staff routes: the internal key, acting for a configured sender.
pub(crate) fn staff_router<Auth: MacroAuthorizationService>(
    broadcasts: Arc<PgBroadcasts>,
    authorization: MacroAuthorizationState<Auth>,
) -> Router {
    Router::new()
        .route("/internal/teammate-broadcasts", post(send::<Auth>))
        .route("/internal/teammate-broadcasts/{id}", get(report::<Auth>))
        .with_state(StaffState {
            broadcasts,
            authorization,
        })
}

/// The sender the internal caller acts for. A person's own session or API
/// key is refused: only an internal service, holding the internal key,
/// sends broadcasts, and only for a configured sender.
fn internal_sender(
    caller: &MacroAuthorizationExtractor<impl MacroAuthorizationService, UserOrInternal>,
) -> Option<&MacroUserIdStr<'static>> {
    (caller.authorization.caller == UserOrInternalCaller::Internal)
        .then_some(&caller.authorization.user.macro_user_id)
}

fn staff_refusal(span: &Span, error: &BroadcastError) -> Response {
    match error {
        BroadcastError::NotAllowed => refused(span, StatusCode::FORBIDDEN, "not_a_sender"),
        BroadcastError::Invalid(reason) => {
            span.record("broadcast.outcome", "invalid");
            (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": { "type": "invalid", "message": reason } })),
            )
                .into_response()
        }
        BroadcastError::Storage(_) => storage_failed(span, error),
    }
}

async fn send<Auth: MacroAuthorizationService>(
    State(state): State<StaffState<Auth>>,
    caller: MacroAuthorizationExtractor<Auth, UserOrInternal>,
    body: Result<Json<NewBroadcast>, axum::extract::rejection::JsonRejection>,
) -> Response {
    let span = tracing::info_span!(
        "broadcast.send_request",
        broadcast.outcome = Empty,
        http.response.status_code = Empty,
        otel.status_code = Empty,
    );
    async {
        let Some(sender) = internal_sender(&caller) else {
            return refused(&span, StatusCode::FORBIDDEN, "not_internal");
        };
        let Ok(Json(broadcast)) = body else {
            return refused(&span, StatusCode::BAD_REQUEST, "invalid");
        };
        let traceparent = hosted_runtimes::domain::telemetry::traceparent();
        match state
            .broadcasts
            .send(sender, broadcast, traceparent.as_deref())
            .await
        {
            Ok(sent) => {
                span.record("broadcast.outcome", "sent");
                span.record("http.response.status_code", 201_i64);
                (StatusCode::CREATED, Json(sent)).into_response()
            }
            Err(error) => staff_refusal(&span, &error),
        }
    }
    .instrument(span.clone())
    .await
}

async fn report<Auth: MacroAuthorizationService>(
    State(state): State<StaffState<Auth>>,
    caller: MacroAuthorizationExtractor<Auth, UserOrInternal>,
    Path(id): Path<Uuid>,
) -> Response {
    let span = tracing::info_span!(
        "broadcast.report_request",
        broadcast.outcome = Empty,
        http.response.status_code = Empty,
        otel.status_code = Empty,
    );
    async {
        let Some(sender) = internal_sender(&caller) else {
            return refused(&span, StatusCode::FORBIDDEN, "not_internal");
        };
        match state.broadcasts.report(sender, id).await {
            Ok(Some(report)) => Json(report).into_response(),
            Ok(None) => refused(&span, StatusCode::NOT_FOUND, "not_found"),
            Err(error) => staff_refusal(&span, &error),
        }
    }
    .instrument(span.clone())
    .await
}

// ---- Teammate routes ----

/// The teammate routes' state.
pub(crate) struct TeammateBroadcasts {
    /// The inner brain key check: neither stopped nor held.
    brains: Arc<dyn BrainAuthenticator>,
    rollout: BrainRollout,
    broadcasts: Arc<PgBroadcasts>,
    /// Notified when a broadcast is sent ([`listen`]).
    sent: Arc<Notify>,
    /// Ends waiting pulls at once.
    shutdown: CancellationToken,
}

impl TeammateBroadcasts {
    pub(crate) fn new(
        brains: Arc<dyn BrainAuthenticator>,
        rollout: BrainRollout,
        broadcasts: Arc<PgBroadcasts>,
        sent: Arc<Notify>,
        shutdown: CancellationToken,
    ) -> Self {
        Self {
            brains,
            rollout,
            broadcasts,
            sent,
            shutdown,
        }
    }

    /// The agent behind the bearer key, if agent teammates are on for it.
    async fn authorize(&self, headers: &HeaderMap, span: &Span) -> Result<String, Response> {
        let Some(bearer) = headers.typed_get::<Authorization<Bearer>>() else {
            return Err(refused(span, StatusCode::UNAUTHORIZED, "unauthenticated"));
        };
        let brain = match self.brains.authenticate(bearer.token()).await {
            Ok(Some(brain)) => brain,
            Ok(None) => return Err(refused(span, StatusCode::UNAUTHORIZED, "unauthenticated")),
            Err(BrainLookupError::Failed(report)) => {
                tracing::error!(error = ?report, "could not authenticate a brain");
                return Err(refused(
                    span,
                    StatusCode::SERVICE_UNAVAILABLE,
                    "unavailable",
                ));
            }
            // Neither happens: this authenticator is the inner one.
            Err(BrainLookupError::Held { .. } | BrainLookupError::Stopped) => {
                return Err(refused(
                    span,
                    StatusCode::SERVICE_UNAVAILABLE,
                    "unavailable",
                ));
            }
        };
        span.record(
            "agent.user.id",
            agent_credentials::telemetry_id(brain.user_id.as_ref()),
        );
        if !self.rollout.enabled(&brain.user_id).await {
            return Err(refused(span, StatusCode::FORBIDDEN, "agent_teammates_off"));
        }
        Ok(brain.user_id.as_ref().to_owned())
    }

    /// The agent's pending broadcasts, waiting up to `wait` for one.
    async fn pull(
        &self,
        agent: &str,
        wait: Duration,
    ) -> Result<(Vec<Delivery>, bool), BroadcastError> {
        // Listen before reading, so a broadcast sent between the read and the
        // wait still wakes this pull.
        let sent = self.sent.notified();
        tokio::pin!(sent);
        sent.as_mut().enable();

        let pending = self.broadcasts.pending(agent).await?;
        if !pending.is_empty() || wait.is_zero() {
            return Ok((pending, false));
        }
        tokio::select! {
            () = sent => {}
            () = tokio::time::sleep(wait) => {}
            () = self.shutdown.cancelled() => return Ok((Vec::new(), true)),
        }
        Ok((self.broadcasts.pending(agent).await?, true))
    }
}

/// The teammate routes, merged into the brain gateway router.
pub(crate) fn teammate_router(state: TeammateBroadcasts) -> Router {
    Router::new()
        .route("/brain/broadcasts/pull", post(pull))
        .route("/brain/broadcasts/ack", post(ack))
        .with_state(Arc::new(state))
        .layer(
            macro_tower_layers::MacroRequestIdAndTracingLayer::new(Duration::from_millis(200))
                .into_inner(),
        )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PullRequest {
    wait_ms: Option<u64>,
}

#[derive(Serialize)]
struct Pulled {
    broadcasts: Vec<Delivery>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AckRequest {
    ids: Vec<Uuid>,
}

async fn pull(
    State(state): State<Arc<TeammateBroadcasts>>,
    headers: HeaderMap,
    body: Result<Json<PullRequest>, axum::extract::rejection::JsonRejection>,
) -> Response {
    let span = tracing::info_span!(
        "broadcast.deliver",
        agent.user.id = Empty,
        broadcast.wait_ms = Empty,
        broadcast.waited = Empty,
        broadcast.count = Empty,
        broadcast.stop = Empty,
        broadcast.outcome = Empty,
        http.response.status_code = Empty,
        otel.status_code = Empty,
    );
    async {
        let wait = match body {
            Ok(Json(PullRequest { wait_ms: None })) => DEFAULT_WAIT,
            Ok(Json(PullRequest {
                wait_ms: Some(wait_ms),
            })) if Duration::from_millis(wait_ms) <= MAX_WAIT => Duration::from_millis(wait_ms),
            _ => return refused(&span, StatusCode::BAD_REQUEST, "invalid_request"),
        };
        span.record(
            "broadcast.wait_ms",
            u64::try_from(wait.as_millis()).unwrap_or(u64::MAX),
        );
        let agent = match state.authorize(&headers, &span).await {
            Ok(agent) => agent,
            Err(refusal) => return refusal,
        };
        match state.pull(&agent, wait).await {
            Ok((broadcasts, waited)) => {
                span.record("broadcast.waited", waited);
                span.record("broadcast.count", broadcasts.len());
                span.record(
                    "broadcast.stop",
                    broadcasts.iter().any(|delivery| {
                        delivery.kind == teammate_broadcast::domain::models::BroadcastKind::Stop
                    }),
                );
                span.record(
                    "broadcast.outcome",
                    if broadcasts.is_empty() {
                        "none"
                    } else {
                        "delivered"
                    },
                );
                span.record("http.response.status_code", 200_i64);
                Json(Pulled { broadcasts }).into_response()
            }
            Err(error) => storage_failed(&span, &error),
        }
    }
    .instrument(span.clone())
    .await
}

async fn ack(
    State(state): State<Arc<TeammateBroadcasts>>,
    headers: HeaderMap,
    body: Result<Json<AckRequest>, axum::extract::rejection::JsonRejection>,
) -> Response {
    let span = tracing::info_span!(
        "broadcast.ack",
        agent.user.id = Empty,
        broadcast.count = Empty,
        broadcast.acked = Empty,
        broadcast.outcome = Empty,
        http.response.status_code = Empty,
        otel.status_code = Empty,
    );
    async {
        let ids = match body {
            Ok(Json(AckRequest { ids })) if ids.len() <= MAX_ACK_IDS => ids,
            _ => return refused(&span, StatusCode::BAD_REQUEST, "invalid_request"),
        };
        span.record("broadcast.count", ids.len());
        let agent = match state.authorize(&headers, &span).await {
            Ok(agent) => agent,
            Err(refusal) => return refusal,
        };
        match state.broadcasts.ack(&agent, &ids).await {
            Ok(acked) => {
                span.record("broadcast.acked", acked);
                span.record("broadcast.outcome", "acked");
                span.record("http.response.status_code", 204_i64);
                StatusCode::NO_CONTENT.into_response()
            }
            Err(error) => storage_failed(&span, &error),
        }
    }
    .instrument(span.clone())
    .await
}
