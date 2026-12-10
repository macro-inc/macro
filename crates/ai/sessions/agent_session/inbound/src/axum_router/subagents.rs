//! Owner-authorized HTTP endpoints for inspecting and stopping a session's
//! subagent runs. Mounted under `/agent-sessions`.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use agent_session_core::model::AgentSessionId;
use agent_session_core::subagent_runs::{
    SubagentRun, SubagentRunError, SubagentRunSnapshot, SubagentRuns,
};
use axum::{
    Json, Router,
    extract::{FromRef, Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use entity_access_core::models::OwnerAccessLevel;
use entity_access_core::ports::EntityAccessService;
use entity_access_inbound::axum_extractors::AgentSessionAccessLevelExtractor;
use macro_authorization_core::ports::MacroAuthorizationService;
use macro_authorization_inbound::{MacroAuthorizationExtractor, MacroAuthorizationState, UserOnly};
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

/// Feature gate checked before the subagent HTTP routes touch the database or
/// runtime. Fails closed (`false`) by default so Flag-OFF deployments execute
/// zero subagent queries even if a client probes these endpoints directly.
pub trait SubagentFeatureGate: Send + Sync + 'static {
    /// Whether the subagent orchestrator feature is enabled for `owner`.
    fn is_enabled<'a>(
        &'a self,
        owner: &'a MacroUserIdStr<'_>,
    ) -> Pin<Box<dyn Future<Output = bool> + Send + 'a>>;
}

/// Fail-closed default gate used until the host wires its experiment resolver.
struct DisabledSubagentGate;

impl SubagentFeatureGate for DisabledSubagentGate {
    fn is_enabled<'a>(
        &'a self,
        _: &'a MacroUserIdStr<'_>,
    ) -> Pin<Box<dyn Future<Output = bool> + Send + 'a>> {
        Box::pin(async { false })
    }
}

/// State for the subagent runs HTTP router.
pub struct SubagentRunsRouterState<Access, Auth> {
    runs: Arc<dyn SubagentRuns>,
    feature_gate: Arc<dyn SubagentFeatureGate>,
    access: Arc<Access>,
    authorization: MacroAuthorizationState<Auth>,
}

impl<Access, Auth> SubagentRunsRouterState<Access, Auth> {
    /// Compose the subagent runs router state. Fails closed until
    /// [`Self::with_feature_gate`] enables subagent routes for opted-in owners.
    pub fn new(
        runs: Arc<dyn SubagentRuns>,
        access: Arc<Access>,
        authorization: MacroAuthorizationState<Auth>,
    ) -> Self {
        Self {
            runs,
            feature_gate: Arc::new(DisabledSubagentGate),
            access,
            authorization,
        }
    }

    /// Gate subagent HTTP endpoints through the host's experiment policy.
    #[must_use]
    pub fn with_feature_gate(mut self, gate: Arc<dyn SubagentFeatureGate>) -> Self {
        self.feature_gate = gate;
        self
    }
}

impl<Access, Auth> Clone for SubagentRunsRouterState<Access, Auth> {
    fn clone(&self) -> Self {
        Self {
            runs: Arc::clone(&self.runs),
            feature_gate: Arc::clone(&self.feature_gate),
            access: Arc::clone(&self.access),
            authorization: self.authorization.clone(),
        }
    }
}

impl<Access, Auth> FromRef<SubagentRunsRouterState<Access, Auth>> for Arc<Access> {
    fn from_ref(state: &SubagentRunsRouterState<Access, Auth>) -> Self {
        Arc::clone(&state.access)
    }
}

impl<Access, Auth> FromRef<SubagentRunsRouterState<Access, Auth>>
    for MacroAuthorizationState<Auth>
{
    fn from_ref(state: &SubagentRunsRouterState<Access, Auth>) -> Self {
        state.authorization.clone()
    }
}

/// Response body for `GET /agent-sessions/{session_id}/subagents`.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ListSubagentRunsResponse {
    /// Live and persisted subagent runs for this session, newest first.
    pub runs: Vec<SubagentRunSnapshot>,
}

/// Transport error for subagent routes.
#[derive(Debug)]
pub struct SubagentRunsApiError(SubagentRunError);

impl From<SubagentRunError> for SubagentRunsApiError {
    fn from(error: SubagentRunError) -> Self {
        Self(error)
    }
}

impl IntoResponse for SubagentRunsApiError {
    fn into_response(self) -> Response {
        match self.0 {
            SubagentRunError::UnknownRun => {
                (StatusCode::NOT_FOUND, self.0.to_string()).into_response()
            }
            SubagentRunError::EmptyTask => {
                (StatusCode::BAD_REQUEST, self.0.to_string()).into_response()
            }
            SubagentRunError::NotParentOwner => {
                (StatusCode::FORBIDDEN, self.0.to_string()).into_response()
            }
            SubagentRunError::Start(error) => {
                (StatusCode::CONFLICT, error.to_string()).into_response()
            }
            SubagentRunError::Internal(error) => {
                tracing::error!(?error, "subagent runs HTTP handler failed");
                (StatusCode::INTERNAL_SERVER_ERROR, "internal server error").into_response()
            }
        }
    }
}

/// Mount under `/agent-sessions` with the other session routers.
pub fn router<Access, Auth>(state: SubagentRunsRouterState<Access, Auth>) -> Router
where
    Access: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    Router::new()
        .route(
            "/{session_id}/subagents",
            get(list_agent_session_subagents::<Access, Auth>),
        )
        .route(
            "/{session_id}/subagents/{run_id}/stop",
            post(stop_agent_session_subagent::<Access, Auth>),
        )
        .with_state(state)
}

#[utoipa::path(
    get,
    path = "/agent-sessions/{session_id}/subagents",
    tag = "agent-sessions",
    operation_id = "list_agent_session_subagents",
    params(("session_id" = Uuid, Path, description = "ID of the parent agent session")),
    responses(
        (status = 200, body = ListSubagentRunsResponse),
        (status = 401, body = String),
        (status = 403, body = String),
        (status = 500, body = String),
    )
)]
/// List live and completed subagent runs for a session owned by the caller.
#[tracing::instrument(skip_all, fields(session_id = %session_id), err(Debug))]
pub async fn list_agent_session_subagents<
    Access: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    _access: AgentSessionAccessLevelExtractor<OwnerAccessLevel, Access, Auth>,
    caller: MacroAuthorizationExtractor<Auth, UserOnly>,
    State(state): State<SubagentRunsRouterState<Access, Auth>>,
    Path(session_id): Path<Uuid>,
) -> Result<Json<ListSubagentRunsResponse>, SubagentRunsApiError> {
    if !state
        .feature_gate
        .is_enabled(&caller.authorization.macro_user_id)
        .await
    {
        return Ok(Json(ListSubagentRunsResponse { runs: Vec::new() }));
    }
    let runs = state
        .runs
        .list(
            &caller.authorization.macro_user_id,
            AgentSessionId::new_from_uuid(session_id),
        )
        .await?;
    Ok(Json(ListSubagentRunsResponse { runs }))
}

#[utoipa::path(
    post,
    path = "/agent-sessions/{session_id}/subagents/{run_id}/stop",
    tag = "agent-sessions",
    operation_id = "stop_agent_session_subagent",
    params(
        ("session_id" = Uuid, Path, description = "ID of the parent agent session"),
        ("run_id" = Uuid, Path, description = "ID of the subagent run to stop"),
    ),
    responses(
        (status = 200, body = SubagentRun),
        (status = 401, body = String),
        (status = 403, body = String),
        (status = 404, body = String),
        (status = 500, body = String),
    )
)]
/// Stop a running background subagent belonging to the caller's session.
#[tracing::instrument(skip_all, fields(session_id = %session_id, run_id = %run_id), err(Debug))]
pub async fn stop_agent_session_subagent<
    Access: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    _access: AgentSessionAccessLevelExtractor<OwnerAccessLevel, Access, Auth>,
    caller: MacroAuthorizationExtractor<Auth, UserOnly>,
    State(state): State<SubagentRunsRouterState<Access, Auth>>,
    Path((session_id, run_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<SubagentRun>, SubagentRunsApiError> {
    if !state
        .feature_gate
        .is_enabled(&caller.authorization.macro_user_id)
        .await
    {
        return Err(SubagentRunsApiError(SubagentRunError::UnknownRun));
    }
    let run = state
        .runs
        .stop(
            &caller.authorization.macro_user_id,
            AgentSessionId::new_from_uuid(session_id),
            run_id,
            false,
        )
        .await?;
    Ok(Json(run))
}
