//! An agent teammate saying when it next has something scheduled (a
//! reminder, a 9:00 wake), so relief keeps its computer awake just before
//! and wakes it if it was hibernated:
//!
//! - `PUT /computers/agents/me/next-wake` `{"at": "<RFC 3339>" | null}`, as
//!   the agent itself (its API key). Answers `{"recorded": bool}`: false when
//!   no Macro computer runs it (an agent on a computer of its own).

#[cfg(test)]
mod test;

use std::sync::Arc;

use axum::extract::{FromRef, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::put;
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use hosted_runtimes_core::service::ComputerError;
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::MacroAuthorizationState, macro_authorization_inbound::UserOnly,
};

/// Records an agent teammate's next scheduled wake: the computer operator.
pub trait NextWakes: Send + Sync + 'static {
    /// The computer operator's `set_agent_next_wake`.
    fn set_agent_next_wake(
        &self,
        agent: &MacroUserIdStr<'static>,
        at: Option<DateTime<Utc>>,
    ) -> impl Future<Output = Result<bool, ComputerError>> + Send;
}

/// The route's state.
pub struct NextWakeState<Wakes, Auth> {
    wakes: Arc<Wakes>,
    authorization_state: MacroAuthorizationState<Auth>,
}

impl<Wakes, Auth> Clone for NextWakeState<Wakes, Auth> {
    fn clone(&self) -> Self {
        Self {
            wakes: Arc::clone(&self.wakes),
            authorization_state: self.authorization_state.clone(),
        }
    }
}

impl<Wakes, Auth> FromRef<NextWakeState<Wakes, Auth>> for MacroAuthorizationState<Auth> {
    fn from_ref(state: &NextWakeState<Wakes, Auth>) -> Self {
        state.authorization_state.clone()
    }
}

/// The route over `wakes`.
pub fn router<Wakes: NextWakes, Auth: MacroAuthorizationService>(
    wakes: Arc<Wakes>,
    authorization_state: MacroAuthorizationState<Auth>,
) -> Router {
    Router::new()
        .route(
            "/computers/agents/me/next-wake",
            put(set_next_wake_handler::<Wakes, Auth>),
        )
        .with_state(NextWakeState {
            wakes,
            authorization_state,
        })
}

/// When the agent next has something scheduled.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NextWakeRequest {
    /// The earliest scheduled firing, or null when nothing is scheduled.
    pub at: Option<DateTime<Utc>>,
}

/// Whether it was recorded.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct NextWakeRecorded {
    /// False when no Macro computer runs the caller as its agent.
    pub recorded: bool,
}

/// Tell Macro when this agent teammate next has something scheduled, so its
/// computer is awake for it.
#[utoipa::path(
    put,
    tag = "computers",
    operation_id = "set_agent_next_wake",
    path = "/computers/agents/me/next-wake",
    request_body = NextWakeRequest,
    responses(
        (status = 200, body = NextWakeRecorded),
        (status = 401, description = "Not signed in"),
        (status = 503, description = "Storage unavailable"),
    )
)]
pub async fn set_next_wake_handler<Wakes: NextWakes, Auth: MacroAuthorizationService>(
    State(state): State<NextWakeState<Wakes, Auth>>,
    caller: MacroAuthorizationExtractor<Auth, UserOnly>,
    Json(request): Json<NextWakeRequest>,
) -> Response {
    let agent = caller.authorization.macro_user_id.clone();
    match state.wakes.set_agent_next_wake(&agent, request.at).await {
        Ok(recorded) => Json(NextWakeRecorded { recorded }).into_response(),
        Err(error) => {
            let status = if error.is_storage_unavailable() {
                StatusCode::SERVICE_UNAVAILABLE
            } else {
                tracing::error!(error = ?error, "could not record an agent's next wake");
                StatusCode::INTERNAL_SERVER_ERROR
            };
            (
                status,
                Json(serde_json::json!({ "message": "could not record the next wake" })),
            )
                .into_response()
        }
    }
}
