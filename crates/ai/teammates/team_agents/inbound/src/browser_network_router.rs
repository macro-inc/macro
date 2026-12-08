//! A team admin's view of an agent's browser network:
//! `GET /team_agents/{agent_user_id}/browser_network/events`. The computer
//! itself is reached by the harness through its guest's socket, which
//! pushes the lease; it calls no route.

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{FromRef, Path, Query, State},
    routing::get,
};
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use model_error_response::ErrorResponse;
use serde::Deserialize;
use uuid::Uuid;
use {
    entity_access_core::models::AdminTeamRole, entity_access_core::ports::EntityAccessService,
    entity_access_inbound::axum_extractors::MacroUserTeamExtractorV2,
};
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::MacroAuthorizationState,
};

use crate::axum_router::AgentPath;
use crate::axum_router::TeamAgentApiError;
use team_agents_core::browser_proxies::{
    BrowserNetworkEvents, BrowserProxyService, EventCursor, MAX_EVENTS_PAGE,
};
use team_agents_core::models::TeamAgentError;

/// Router state.
pub struct BrowserNetworkRouterState<S, Eas, Auth> {
    /// The pool.
    pub service: Arc<S>,
    /// The entity access service, for the agent's team.
    pub entity_access_service: Arc<Eas>,
    /// State for request authorization.
    pub authorization_state: MacroAuthorizationState<Auth>,
}

impl<S, Eas, Auth> Clone for BrowserNetworkRouterState<S, Eas, Auth> {
    fn clone(&self) -> Self {
        Self {
            service: self.service.clone(),
            entity_access_service: self.entity_access_service.clone(),
            authorization_state: self.authorization_state.clone(),
        }
    }
}

impl<S, Eas, Auth> FromRef<BrowserNetworkRouterState<S, Eas, Auth>> for Arc<Eas> {
    fn from_ref(state: &BrowserNetworkRouterState<S, Eas, Auth>) -> Self {
        state.entity_access_service.clone()
    }
}

impl<S, Eas, Auth> FromRef<BrowserNetworkRouterState<S, Eas, Auth>>
    for MacroAuthorizationState<Auth>
{
    fn from_ref(state: &BrowserNetworkRouterState<S, Eas, Auth>) -> Self {
        state.authorization_state.clone()
    }
}

/// `GET /{agent_user_id}/browser_network/events` for a team admin, to merge
/// into the team agents router.
pub fn browser_network_router<S, Eas, Auth, T>(
    state: BrowserNetworkRouterState<S, Eas, Auth>,
) -> Router<T>
where
    S: BrowserProxyService,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
    T: Send + Sync + 'static,
{
    Router::new()
        .route(
            "/{agent_user_id}/browser_network/events",
            get(browser_network_events_handler::<S, Eas, Auth>),
        )
        .with_state(state)
}

/// Where a page of events starts: before this event, from the previous
/// page's `nextCursor`; both or neither.
#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(rename_all = "camelCase")]
pub struct EventsQuery {
    /// The previous page's `nextCursor.at`.
    pub before_at: Option<chrono::DateTime<chrono::Utc>>,
    /// The previous page's `nextCursor.id`.
    pub before_id: Option<Uuid>,
    /// At most this many (default and most: 100).
    pub limit: Option<u16>,
}

/// An agent's browser network events, newest first: when it leased a
/// residential IP, moved to another, lost one, or browsed directly for
/// want of one. Requires a team admin or owner of the agent's team.
#[utoipa::path(
    get,
    tag = "team-agents",
    operation_id = "list_team_agent_browser_network_events",
    path = "/team_agents/{agent_user_id}/browser_network/events",
    params(AgentPath, EventsQuery),
    responses(
        (status = 200, body = BrowserNetworkEvents),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn browser_network_events_handler<S, Eas, Auth>(
    access: MacroUserTeamExtractorV2<AdminTeamRole, Eas, Auth>,
    State(state): State<BrowserNetworkRouterState<S, Eas, Auth>>,
    Path(path): Path<AgentPath>,
    Query(query): Query<EventsQuery>,
) -> Result<Json<BrowserNetworkEvents>, TeamAgentApiError>
where
    S: BrowserProxyService,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let agent = MacroUserIdStr::parse_from_str(&path.agent_user_id)
        .map(MacroUserIdStr::into_owned)
        .map_err(|_| TeamAgentError::InvalidAgentId)?;
    let before = match (query.before_at, query.before_id) {
        (Some(at), Some(id)) => Some(EventCursor { at, id }),
        (None, None) => None,
        _ => return Err(TeamAgentError::InvalidCursor.into()),
    };
    Ok(Json(
        state
            .service
            .events(
                access.entity_access_receipt,
                &agent,
                before,
                query.limit.unwrap_or(MAX_EVENTS_PAGE),
            )
            .await?,
    ))
}
