//! Thin transport adapter for a session's agent reporting its work status from code mode.

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::post,
};
use entity_access::domain::ports::EntityAccessService;
use macro_authorization::{ActingUser, MacroAuthorizationExtractor, MacroAuthorizationService};
use macro_uuid::Uuid;
use serde::Deserialize;
use utoipa::ToSchema;

use super::{AgentSessionApiError, AgentSessionRouterState};
use crate::domain::{
    model::AgentSessionId,
    session_status::{SessionWorkStatus, WorkStatus, WorkStatusReport},
};

/// Work status routes, mounted below `/agent-sessions`.
pub fn agent_session_work_status_router<Access, Auth, S>(
    state: AgentSessionRouterState<Arc<dyn SessionWorkStatus>, Access, Auth>,
) -> Router<S>
where
    Access: EntityAccessService,
    Auth: MacroAuthorizationService,
    S: Clone + Send + Sync + 'static,
{
    Router::new()
        .route(
            "/{session_id}/work-status",
            post(set_agent_session_work_status::<Access, Auth>),
        )
        .with_state(state)
}

/// The work status to report.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SetWorkStatusRequest {
    /// Where the requested work stands.
    pub status: WorkStatus,
}

#[utoipa::path(
    post,
    path = "/agent-sessions/{session_id}/work-status",
    tag = "agent-sessions",
    operation_id = "set_agent_session_work_status",
    params(("session_id" = Uuid, Path, description = "ID of the agent session")),
    request_body = SetWorkStatusRequest,
    responses(
        (status = 200, body = WorkStatusReport),
        (status = 400, body = String),
        (status = 401, body = String),
        (status = 403, body = String, description = "the credential is not this session's own code execution"),
        (status = 404, body = String),
        (status = 500, body = String),
    )
)]
/// Report where the work this session was asked to do stands. Only the session's own code
/// execution may: its credential's validated invocation must belong to this session, so a
/// person's token, or another session's, is refused.
#[tracing::instrument(skip_all, fields(session_id = %session_id), err(level = "warn", Debug))]
pub async fn set_agent_session_work_status<
    Access: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    State(state): State<AgentSessionRouterState<Arc<dyn SessionWorkStatus>, Access, Auth>>,
    _caller: MacroAuthorizationExtractor<Auth, ActingUser>,
    Path(session_id): Path<Uuid>,
    Json(request): Json<SetWorkStatusRequest>,
) -> Result<Json<WorkStatusReport>, WorkStatusApiError> {
    // The invocation is validated against its session where the request came in
    // (`agent_correlation::inbound::propagate`); nothing in the request names it.
    if agent_correlation::context::current_session() != Some(session_id) {
        return Err(WorkStatusApiError::NotTheSession);
    }
    let report = state
        .service
        .append_status(AgentSessionId::new_from_uuid(session_id), request.status)
        .await?;
    Ok(Json(report))
}

/// Transport error for work status reports.
#[derive(Debug)]
pub enum WorkStatusApiError {
    /// The credential is not the session's own code execution.
    NotTheSession,
    /// The domain rejected the report.
    Session(AgentSessionApiError),
}

impl From<crate::domain::error::AgentSessionError> for WorkStatusApiError {
    fn from(error: crate::domain::error::AgentSessionError) -> Self {
        Self::Session(error.into())
    }
}

/// Why a credential other than the session's own code execution is refused.
const NOT_THE_SESSION: &str = "only this session's own code execution can report its work status";

impl IntoResponse for WorkStatusApiError {
    fn into_response(self) -> Response {
        match self {
            Self::NotTheSession => (StatusCode::FORBIDDEN, NOT_THE_SESSION).into_response(),
            Self::Session(error) => error.into_response(),
        }
    }
}
