//! Thin transport adapter linking a session to the Macro project it works on.

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::put,
};
use entity_access_core::ports::EntityAccessService;
use macro_uuid::Uuid;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::ActingUser,
    macro_authorization_inbound::MacroAuthorizationExtractor,
};

use super::{AgentSessionApiError, AgentSessionRouterState};
use agent_session_core::{
    model::AgentSessionId,
    session_project::{SessionProjectError, SessionProjects},
};

/// Project routes, mounted below `/agent-sessions`.
pub fn agent_session_project_router<Access, Auth, S>(
    state: AgentSessionRouterState<Arc<dyn SessionProjects>, Access, Auth>,
) -> Router<S>
where
    Access: EntityAccessService,
    Auth: MacroAuthorizationService,
    S: Clone + Send + Sync + 'static,
{
    Router::new()
        .route(
            "/{session_id}/project",
            put(link_agent_session_project::<Access, Auth>),
        )
        .with_state(state)
}

/// The project to link a session to.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct LinkProjectRequest {
    /// The project's id.
    pub project_id: Uuid,
}

/// The project a session is now linked to.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct LinkedProjectResponse {
    /// The project's id.
    pub project_id: Uuid,
    /// The project's name.
    pub name: String,
}

#[utoipa::path(
    put,
    path = "/agent-sessions/{session_id}/project",
    tag = "agent-sessions",
    operation_id = "link_agent_session_project",
    params(("session_id" = Uuid, Path, description = "ID of the agent session")),
    request_body = LinkProjectRequest,
    responses(
        (status = 200, body = LinkedProjectResponse),
        (status = 400, body = String),
        (status = 401, body = String),
        (status = 403, body = String),
        (status = 404, body = String),
        (status = 500, body = String),
    )
)]
/// Link a session the caller owns to a project they can view, replacing any earlier
/// project. The session's task is unchanged.
#[tracing::instrument(skip_all, err(Debug))]
pub async fn link_agent_session_project<
    Access: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    State(state): State<AgentSessionRouterState<Arc<dyn SessionProjects>, Access, Auth>>,
    caller: MacroAuthorizationExtractor<Auth, ActingUser>,
    Path(session_id): Path<Uuid>,
    Json(request): Json<LinkProjectRequest>,
) -> Result<Json<LinkedProjectResponse>, SessionProjectApiError> {
    let linked = state
        .service
        .link_project(
            AgentSessionId::new_from_uuid(session_id),
            &caller.authorization.user.macro_user_id,
            &request.project_id.to_string(),
        )
        .await?;
    Ok(Json(LinkedProjectResponse {
        project_id: linked.project_id,
        name: linked.name,
    }))
}

/// Transport error for project links.
#[derive(Debug)]
pub struct SessionProjectApiError(SessionProjectError);

impl From<SessionProjectError> for SessionProjectApiError {
    fn from(error: SessionProjectError) -> Self {
        Self(error)
    }
}

impl IntoResponse for SessionProjectApiError {
    fn into_response(self) -> Response {
        match self.0 {
            SessionProjectError::InvalidProjectReference => {
                (StatusCode::BAD_REQUEST, self.0.to_string()).into_response()
            }
            SessionProjectError::ProjectNotFound => {
                (StatusCode::NOT_FOUND, self.0.to_string()).into_response()
            }
            SessionProjectError::Session(error) => {
                AgentSessionApiError::from(error).into_response()
            }
            SessionProjectError::Unavailable(report) => {
                tracing::error!(%report, "could not link the session's project");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "could not link the project",
                )
                    .into_response()
            }
        }
    }
}
