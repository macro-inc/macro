//! `POST /brain/status`: an agent teammate reports its live status line and
//! learns whether anyone sees it (its screen, or a 1:1 direct message with
//! it), so it composes a line only for someone watching.
//!
//! Authenticated by the agent's own Macro API key and served only with
//! `enable-agent-teammates` on for its creator, like every `/brain/*`
//! route, but neither held while a person drives the agent's computer nor
//! admitted to spend credits: the report is free and its line is what the
//! driver's viewer shows. The line itself lives in `team_agents`
//! ([`team_agents_core::activity`]).

use std::sync::Arc;
use std::time::Duration;

use axum::{
    Json, Router,
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::post,
};
use axum_extra::headers::{Authorization, HeaderMapExt, authorization::Bearer};
use serde::{Deserialize, Serialize};
use tracing::{Instrument as _, field::Empty};
use {
    team_agents_core::activity::ActivityAudience, team_agents_core::activity::ActivityKind,
    team_agents_core::activity::ActivityLine, team_agents_core::activity::ActivityReport,
    team_agents_core::activity::ActivityReports, team_agents_core::activity::ActivityStore,
};

use crate::anthropic_gateway::brain::{BrainAuthenticator, BrainRollout, PgBrainAuthenticator};

mod audience;

pub(crate) use audience::HarnessActivityAudience;

#[cfg(test)]
mod test;

/// Largest request body; a line is at most 80 characters.
const MAX_REQUEST_BYTES: usize = 4 * 1024;

/// The status route's state.
pub(crate) struct BrainStatus<Store, Audience> {
    /// The brains' key lookup without the drive hold.
    brains: Arc<dyn BrainAuthenticator>,
    rollout: BrainRollout,
    reports: ActivityReports<Store, Audience>,
}

impl<Store: ActivityStore, Audience: ActivityAudience> BrainStatus<Store, Audience> {
    /// Authenticate agents' keys in `pool` without the drive hold that
    /// wraps the other brain routes' authenticator: a report goes through
    /// while a person drives.
    pub(crate) fn new(
        pool: sqlx::PgPool,
        rollout: BrainRollout,
        reports: ActivityReports<Store, Audience>,
    ) -> Self {
        Self::with_authenticator(Arc::new(PgBrainAuthenticator::new(pool)), rollout, reports)
    }

    fn with_authenticator(
        brains: Arc<dyn BrainAuthenticator>,
        rollout: BrainRollout,
        reports: ActivityReports<Store, Audience>,
    ) -> Self {
        Self {
            brains,
            rollout,
            reports,
        }
    }
}

/// The status route, merged into the egress gateway router.
pub(crate) fn router<Store: ActivityStore, Audience: ActivityAudience>(
    status: BrainStatus<Store, Audience>,
) -> Router {
    Router::new()
        .route("/brain/status", post(report::<Store, Audience>))
        .with_state(Arc::new(status))
        .layer(
            macro_tower_layers::MacroRequestIdAndTracingLayer::new(Duration::from_millis(200))
                .into_inner(),
        )
}

/// Largest time a listening session may still have: the runtime caps a
/// session at ten minutes, and its report may be a little late.
const MAX_LISTENING_AHEAD: chrono::TimeDelta = chrono::TimeDelta::minutes(15);

/// What the agent sends: `line: null` only asks who watches.
/// `listening_until` is the end of the listening session running now; a
/// runtime from before listening sends none.
#[derive(Deserialize)]
struct StatusRequest {
    line: Option<String>,
    kind: ActivityKind,
    #[serde(default)]
    listening_until: Option<chrono::DateTime<chrono::Utc>>,
}

/// Who sees the line.
#[derive(Debug, Serialize)]
struct StatusResponse {
    watched: bool,
    screen: bool,
    dm: bool,
}

async fn report<Store: ActivityStore, Audience: ActivityAudience>(
    State(status): State<Arc<BrainStatus<Store, Audience>>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    // Ids, counts and outcomes only: never the line.
    let span = tracing::info_span!(
        "brain_status.report",
        agent.user.id = Empty,
        agent.team.id = Empty,
        activity.kind = Empty,
        activity.listening = Empty,
        activity.line_sent = Empty,
        activity.changed = Empty,
        activity.screen = Empty,
        activity.dm = Empty,
        activity.dm_channels = Empty,
        activity.failed_lookups = Empty,
        activity.pushed = Empty,
        activity.push_failed = Empty,
        activity.reused = Empty,
        activity.outcome = Empty,
        http.response.status_code = Empty,
        otel.status_code = Empty,
    );

    let Some(bearer) = headers.typed_get::<Authorization<Bearer>>() else {
        return refusal(
            &span,
            StatusCode::UNAUTHORIZED,
            "unauthorized",
            "send the agent's API key",
        );
    };
    let brain = match status
        .brains
        .authenticate(bearer.token())
        .instrument(span.clone())
        .await
    {
        Ok(Some(brain)) => brain,
        Ok(None) => {
            return refusal(
                &span,
                StatusCode::UNAUTHORIZED,
                "unauthorized",
                "not an agent's key",
            );
        }
        // The unheld authenticator only fails its lookup: it never holds.
        Err(error) => {
            tracing::error!(parent: &span, error = ?error, "could not authenticate a brain");
            return refusal(
                &span,
                StatusCode::SERVICE_UNAVAILABLE,
                "unavailable",
                "try again shortly",
            );
        }
    };
    span.record(
        "agent.user.id",
        agent_credentials::telemetry_id(brain.user_id.as_ref()),
    );
    span.record("agent.team.id", tracing::field::display(brain.team_id));
    if !status.rollout.enabled(&brain.user_id).await {
        return refusal(
            &span,
            StatusCode::FORBIDDEN,
            "forbidden",
            "agent teammates are off for this agent",
        );
    }

    if body.len() > MAX_REQUEST_BYTES {
        return refusal(
            &span,
            StatusCode::PAYLOAD_TOO_LARGE,
            "invalid_request",
            "the request is too large",
        );
    }
    let Ok(request) = serde_json::from_slice::<StatusRequest>(&body) else {
        return refusal(
            &span,
            StatusCode::BAD_REQUEST,
            "invalid_request",
            r#"send {"line": string | null, "kind": "working" | "idle"}"#,
        );
    };
    if request
        .listening_until
        .is_some_and(|until| until > chrono::Utc::now() + MAX_LISTENING_AHEAD)
    {
        return refusal(
            &span,
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "listening_until is more than 15 minutes away",
        );
    }
    span.record("activity.kind", request.kind.as_ref());
    span.record("activity.listening", request.listening_until.is_some());
    span.record("activity.line_sent", request.line.is_some());
    let line = match request
        .line
        .as_deref()
        .map(ActivityLine::try_new)
        .transpose()
    {
        Ok(line) => line,
        Err(invalid) => {
            return refusal(
                &span,
                StatusCode::BAD_REQUEST,
                "invalid_line",
                &invalid.to_string(),
            );
        }
    };

    let reported = match status
        .reports
        .report(
            &brain.user_id,
            brain.team_id,
            ActivityReport {
                line,
                kind: request.kind,
                listening_until: request.listening_until,
            },
        )
        .instrument(span.clone())
        .await
    {
        Ok(reported) => reported,
        Err(error) => {
            tracing::error!(parent: &span, error = ?error, "could not report an agent's line");
            return refusal(
                &span,
                StatusCode::SERVICE_UNAVAILABLE,
                "unavailable",
                "try again shortly",
            );
        }
    };

    span.record("activity.changed", reported.changed);
    span.record("activity.screen", reported.watching.screen);
    span.record("activity.dm", reported.watching.dm);
    span.record("activity.dm_channels", reported.dm_channels);
    span.record("activity.failed_lookups", reported.failed_lookups);
    span.record("activity.pushed", reported.pushed);
    span.record("activity.push_failed", reported.push_failed);
    span.record("activity.reused", reported.reused);
    span.record("activity.outcome", "reported");
    span.record("http.response.status_code", 200);
    Json(StatusResponse {
        watched: reported.watching.watched(),
        screen: reported.watching.screen,
        dm: reported.watching.dm,
    })
    .into_response()
}

/// A refusal as `{"error": message}`, recorded on `span`.
fn refusal(
    span: &tracing::Span,
    status: StatusCode,
    outcome: &'static str,
    message: &str,
) -> Response {
    span.record("activity.outcome", outcome);
    span.record("http.response.status_code", i64::from(status.as_u16()));
    if status.is_server_error() {
        span.record("otel.status_code", "ERROR");
    }
    (status, Json(serde_json::json!({ "error": message }))).into_response()
}
