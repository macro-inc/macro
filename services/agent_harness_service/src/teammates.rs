//! Agent teammates' wakes and spending limits (`crates/teammate_billing`) and
//! their work log (`crates/teammate_work_log`): the gateways' wake stamps and
//! cap, the runtime's `/brain/teammate/*` calls, the people's reads and
//! limits, and the worker that turns take-overs into log rows.
//!
//! - `wakes`: the stamper the gateways hold, and the runtime's finish.
//! - `spending`: the cap every brain route asks, and the limits' routes.
//! - `work_log`: the runtime's rows and the people's read.
//! - `take_overs`: the worker logging take-overs.
//! - `teams`: teams and roles, from their owning crates.

mod compose;
mod spending;
mod take_overs;
mod teams;
#[cfg(test)]
mod test;
#[cfg(test)]
pub(crate) mod test_caps;
mod wakes;
mod work_log;

use std::sync::Arc;

use axum::{
    Json, Router,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::post,
};
use axum_extra::headers::{Authorization, HeaderMapExt, authorization::Bearer};

pub(crate) use compose::{Composition, Teammates};
use spending::{Spending, SpendingReads, cap, spending, spending_router};
use take_overs::{TakeOverSync, spawn_worker};
use teams::HarnessTeams;
pub(crate) use wakes::{BAD_WAKE, WakeStamper, named_wake};
use wakes::{Wakes, wakes};
use work_log::{WorkLog, WorkLogReads, work_log, work_log_reads_router};

use crate::anthropic_gateway::brain::{
    BrainAuthenticator, BrainCaller, BrainLookupError, BrainRollout,
};

/// The entity access the work log checks links and teams with.
pub(crate) type Access = entity_access::domain::service::EntityAccessServiceImpl<
    entity_access::outbound::PgAccessRepository,
>;

/// What the `/brain/teammate/*` routes share.
pub(crate) struct TeammateRoutes {
    pub(crate) wakes: Arc<Wakes>,
    pub(crate) work_log: Arc<WorkLog>,
    pub(crate) spending: Arc<Spending>,
    pub(crate) brains: Arc<dyn BrainAuthenticator>,
    pub(crate) rollout: BrainRollout,
}

/// `/brain/teammate/*`: the runtime's own calls, with the teammate's API key.
pub(crate) fn router(state: TeammateRoutes) -> Router {
    Router::new()
        .route(
            "/brain/teammate/wakes/{wake_id}/finish",
            post(wakes::finish),
        )
        .route("/brain/teammate/work-log", post(work_log::write_work_log))
        .route("/brain/teammate/budget", post(spending::read_own_budget))
        .with_state(Arc::new(state))
}

/// A refusal's body.
#[derive(serde::Serialize)]
struct Refusal<'a> {
    code: &'static str,
    message: &'a str,
}

fn refusal(
    span: &tracing::Span,
    status: StatusCode,
    code: &'static str,
    message: &str,
) -> Response {
    span.record("http.response.status_code", i64::from(status.as_u16()));
    span.record("outcome", code);
    if status.is_server_error() {
        span.record("otel.status_code", "ERROR");
    }
    (status, Json(Refusal { code, message })).into_response()
}

/// The teammate a `/brain/teammate/*` call is from, by its key.
async fn caller(
    state: &TeammateRoutes,
    headers: &HeaderMap,
    span: &tracing::Span,
) -> Result<BrainCaller, Response> {
    let Some(bearer) = headers.typed_get::<Authorization<Bearer>>() else {
        return Err(refusal(
            span,
            StatusCode::UNAUTHORIZED,
            "unauthenticated",
            "a teammate API key is required",
        ));
    };
    let brain = match state.brains.authenticate(bearer.token()).await {
        Ok(Some(brain)) => brain,
        Ok(None) => {
            return Err(refusal(
                span,
                StatusCode::UNAUTHORIZED,
                "unauthenticated",
                "not a live teammate's key",
            ));
        }
        Err(BrainLookupError::Held { retry_after }) => {
            let mut response = refusal(
                span,
                StatusCode::SERVICE_UNAVAILABLE,
                "held",
                "a person is driving the computer",
            );
            response.headers_mut().insert(
                axum::http::header::RETRY_AFTER,
                axum::http::HeaderValue::from(retry_after.as_secs()),
            );
            return Err(response);
        }
        Err(BrainLookupError::Failed(report)) => {
            tracing::error!(parent: span, error = ?report, "could not authenticate a teammate");
            return Err(refusal(
                span,
                StatusCode::SERVICE_UNAVAILABLE,
                "unavailable",
                "try again",
            ));
        }
    };
    if !state.rollout.enabled(&brain.user_id).await {
        return Err(refusal(
            span,
            StatusCode::FORBIDDEN,
            "forbidden",
            "agent teammates are off",
        ));
    }
    span.record(
        "agent.user.id",
        agent_credentials::telemetry_id(brain.user_id.as_ref()),
    );
    span.record("agent.team.id", tracing::field::display(brain.team_id));
    Ok(brain)
}
