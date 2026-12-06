//! Wakes: the stamper the brain gateways hold, the wake a call names, and the
//! runtime's finish.

use std::{future::Future, pin::Pin, sync::Arc};

use agent_wake::{WAKE_HEADER, WakeId, WakeIdError};
use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
};
use chrono::{DateTime, Utc};
use tracing::{Instrument, field::Empty};
use uuid::Uuid;
use {
    teammate_billing_core::models::WakeStamp, teammate_billing_core::ports::FinishOutcome,
    teammate_billing_core::ports::SystemClock, teammate_billing_core::service::TeammateWakes,
    teammate_billing_outbound::pg_wake_ledger::PgWakeLedger,
};

use super::{TeammateRoutes, caller, refusal};

/// The wake service the harness runs.
pub(crate) type Wakes = TeammateWakes<PgWakeLedger, SystemClock>;

/// Compose the wakes on the harness's pool.
pub(crate) fn wakes(pool: sqlx::PgPool) -> Arc<Wakes> {
    Arc::new(TeammateWakes::new(PgWakeLedger::new(pool), SystemClock))
}

/// What a call sending a wake header that names no wake is told.
pub(crate) const BAD_WAKE: &str =
    "x-macro-agent-session-id names no wake: send a UUIDv7 from the last day, or no header";

/// The wake a call names in [`WAKE_HEADER`]: none when it sends none, an
/// error when its header names no wake. Every teammate route reads it here.
pub(crate) fn named_wake(
    headers: &HeaderMap,
    now: DateTime<Utc>,
) -> Result<Option<WakeId>, WakeIdError> {
    WakeId::from_header(headers.get(WAKE_HEADER).map(HeaderValue::as_bytes), now)
}

/// What the gateways stamp a teammate's model calls with. Object-safe: the
/// Anthropic gateway's usage meter holds an `Arc<dyn WakeStamper>`.
pub(crate) trait WakeStamper: Send + Sync + 'static {
    /// Record the call on its wake. A failure is logged here and never the
    /// caller's: the call goes on, and the next stamp catches the wake up.
    fn stamp(&self, stamp: WakeStamp) -> Pin<Box<dyn Future<Output = ()> + Send + '_>>;
}

impl WakeStamper for Wakes {
    fn stamp(&self, stamp: WakeStamp) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
        Box::pin(async move {
            if let Err(error) = TeammateWakes::stamp(self, &stamp).await {
                tracing::error!(error = ?error, agent.wake.id = %stamp.wake, "could not stamp a teammate's wake");
            }
        })
    }
}

/// What a finish says.
#[derive(serde::Serialize)]
struct Finished {
    /// Whether an open wake was marked finished.
    finished: bool,
}

/// `POST /brain/teammate/wakes/{wake_id}/finish`: the runtime's wake is done.
/// Idempotent; a wake that never called the model, or finished, changes
/// nothing.
pub(super) async fn finish(
    State(state): State<Arc<TeammateRoutes>>,
    Path(wake_id): Path<Uuid>,
    headers: HeaderMap,
) -> Response {
    let span = tracing::info_span!(
        "teammate.wake.finish_request",
        agent.wake.id = %wake_id,
        agent.user.id = Empty,
        agent.team.id = Empty,
        outcome = Empty,
        http.response.status_code = Empty,
        otel.status_code = Empty,
    );
    async {
        let brain = match caller(&state, &headers, &span).await {
            Ok(brain) => brain,
            Err(response) => return response,
        };
        let Ok(wake) = WakeId::of(wake_id, Utc::now()) else {
            return refusal(&span, StatusCode::BAD_REQUEST, "invalid_input", BAD_WAKE);
        };
        match state.wakes.finish(&brain.user_id, wake).await {
            Ok(outcome) => {
                let finished = outcome == FinishOutcome::Finished;
                span.record("outcome", if finished { "finished" } else { "unknown" });
                span.record("http.response.status_code", 200);
                Json(Finished { finished }).into_response()
            }
            Err(error) => {
                tracing::error!(parent: &span, error = ?error, "could not finish a teammate's wake");
                refusal(
                    &span,
                    StatusCode::SERVICE_UNAVAILABLE,
                    "unavailable",
                    "try again; the wake ends when it goes idle",
                )
            }
        }
    }
    .instrument(span.clone())
    .await
}
