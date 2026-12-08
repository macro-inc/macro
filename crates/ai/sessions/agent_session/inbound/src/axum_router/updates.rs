//! Thin transport adapter for the caller's coding sessions awaiting them.

use axum::{
    Json, Router,
    extract::{Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::get,
};
use entity_access_core::ports::EntityAccessService;
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::ActingUser,
    macro_authorization_inbound::MacroAuthorizationExtractor,
};

use super::AgentSessionRouterState;
use agent_session_core::{
    coding_agents::CodingAgentError,
    updates::{AgentUpdates, CodingAgentUpdatesRepo, list_stalled_updates, list_updates},
};
use serde::Deserialize;
use utoipa::IntoParams;

/// Which updates to list.
#[derive(Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct UpdatesQuery {
    /// `stalled` lists only stalled sessions and reads no session log, for clients that
    /// refresh on a timer; omitted lists every kind.
    #[param(value_type = Option<String>)]
    pub kind: Option<UpdatesKindFilter>,
}

/// The one filter the route takes.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdatesKindFilter {
    /// Only sessions stalled for over 20 minutes.
    Stalled,
}

/// The updates route, mounted below `/agent-sessions`.
pub fn agent_session_updates_router<T, Access, Auth, S>(
    state: AgentSessionRouterState<T, Access, Auth>,
) -> Router<S>
where
    T: CodingAgentUpdatesRepo,
    Access: EntityAccessService,
    Auth: MacroAuthorizationService,
    S: Clone + Send + Sync + 'static,
{
    Router::new()
        .route(
            "/updates",
            get(list_agent_session_updates::<T, Access, Auth>),
        )
        .with_state(state)
}

#[utoipa::path(
    get,
    path = "/agent-sessions/updates",
    tag = "agent-sessions",
    operation_id = "list_agent_session_updates",
    params(UpdatesQuery),
    responses(
        (status = 200, body = AgentUpdates),
        (status = 401, body = String),
        (status = 500, body = String),
    )
)]
/// The caller's coding sessions waiting for their answer, or stalled for over 20 minutes,
/// newest activity first.
#[tracing::instrument(skip_all, err(Debug))]
pub async fn list_agent_session_updates<
    T: CodingAgentUpdatesRepo,
    Access: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    State(state): State<AgentSessionRouterState<T, Access, Auth>>,
    caller: MacroAuthorizationExtractor<Auth, ActingUser>,
    Query(query): Query<UpdatesQuery>,
) -> Result<Json<AgentUpdates>, UpdatesApiError> {
    let owner = caller.authorization.user.macro_user_id;
    let repo = state.service.as_ref();
    Ok(Json(match query.kind {
        Some(UpdatesKindFilter::Stalled) => list_stalled_updates(repo, owner).await?,
        None => list_updates(repo, owner).await?,
    }))
}

/// Transport error for updates.
#[derive(Debug)]
pub struct UpdatesApiError(CodingAgentError);

impl From<CodingAgentError> for UpdatesApiError {
    fn from(error: CodingAgentError) -> Self {
        Self(error)
    }
}

impl IntoResponse for UpdatesApiError {
    fn into_response(self) -> Response {
        (StatusCode::INTERNAL_SERVER_ERROR, self.0.to_string()).into_response()
    }
}
