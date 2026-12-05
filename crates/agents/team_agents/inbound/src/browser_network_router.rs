//! The routes an agent's computer keeps its browser network with, under
//! `/team_agents/me/browser_network`, with the computer's browser network
//! key, never the agent's own.

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{FromRef, FromRequestParts, Path, Query, State},
    http::{StatusCode, header, request::Parts},
    response::{IntoResponse, Response},
    routing::{get, post},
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
use team_agents_core::browser_network::key::{BROWSER_NETWORK_KEY_HEADER, BrowserNetworkKey};
use team_agents_core::browser_network::{
    AgentBrowserNetwork, LeaseRenewed, ProxyFailed, RenewLease,
};
use team_agents_core::browser_proxies::{
    BrowserNetworkEvents, BrowserProxyService, ComputerCaller, EventCursor, MAX_EVENTS_PAGE,
};
use team_agents_core::models::TeamAgentError;

#[cfg(test)]
mod test;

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

/// The calling computer, from its browser network key
/// ([`BROWSER_NETWORK_KEY_HEADER`]): 403 for a missing or unknown key and
/// for any other credential, the agent's own Macro key among them.
pub struct BrowserNetworkComputer(pub ComputerCaller);

impl<S, Eas, Auth> FromRequestParts<BrowserNetworkRouterState<S, Eas, Auth>>
    for BrowserNetworkComputer
where
    S: BrowserProxyService,
    Eas: Send + Sync + 'static,
    Auth: Send + Sync + 'static,
{
    type Rejection = TeamAgentApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &BrowserNetworkRouterState<S, Eas, Auth>,
    ) -> Result<Self, Self::Rejection> {
        let key = parts
            .headers
            .get(BROWSER_NETWORK_KEY_HEADER)
            .and_then(|value| value.to_str().ok())
            .and_then(BrowserNetworkKey::parse)
            .ok_or(TeamAgentError::Forbidden(
                "the browser network takes only its computer's browser network key",
            ))?;
        Ok(Self(state.service.computer(&key).await?))
    }
}

/// `GET /me/browser_network`, `POST /me/browser_network/renew` and
/// `POST /me/browser_network/failed` for the agent's computer, and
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
            "/me/browser_network",
            get(own_browser_network_handler::<S, Eas, Auth>),
        )
        .route(
            "/me/browser_network/renew",
            post(renew_browser_proxy_lease_handler::<S, Eas, Auth>),
        )
        .route(
            "/me/browser_network/failed",
            post(report_browser_proxy_failed_handler::<S, Eas, Auth>),
        )
        .route(
            "/{agent_user_id}/browser_network/events",
            get(browser_network_events_handler::<S, Eas, Auth>),
        )
        .with_state(state)
}

/// The calling computer's browser network, with the computer's browser
/// network key (403 for any other credential): the residential proxy its
/// agent leases (taken now when one is free), with its sign-in, or direct
/// while the pool has none free. Never cached. 404 for an agent without a
/// live computer.
#[utoipa::path(
    get,
    tag = "team-agents",
    operation_id = "get_own_team_agent_browser_network",
    path = "/team_agents/me/browser_network",
    params(("x-macro-browser-network-key" = String, Header, description = "The computer's browser network key, issued with its enrollment")),
    responses(
        (status = 200, body = AgentBrowserNetwork),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn own_browser_network_handler<S, Eas, Auth>(
    BrowserNetworkComputer(caller): BrowserNetworkComputer,
    State(state): State<BrowserNetworkRouterState<S, Eas, Auth>>,
) -> Result<Response, TeamAgentApiError>
where
    S: BrowserProxyService,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let network = state.service.own_network(caller).await?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(network)).into_response())
}

/// The computer renews the lease its browser runs on (the proxy and its
/// generation), every few minutes while it runs, or asks, browsing directly,
/// whether a proxy freed up. `kept` only when both match the agent's lease;
/// `changed` means read the network again and restart the browser on it.
#[utoipa::path(
    post,
    tag = "team-agents",
    operation_id = "renew_own_team_agent_browser_proxy",
    path = "/team_agents/me/browser_network/renew",
    params(("x-macro-browser-network-key" = String, Header, description = "The computer's browser network key, issued with its enrollment")),
    request_body = RenewLease,
    responses(
        (status = 200, body = LeaseRenewed),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn renew_browser_proxy_lease_handler<S, Eas, Auth>(
    BrowserNetworkComputer(caller): BrowserNetworkComputer,
    State(state): State<BrowserNetworkRouterState<S, Eas, Auth>>,
    Json(renewal): Json<RenewLease>,
) -> Result<Json<LeaseRenewed>, TeamAgentApiError>
where
    S: BrowserProxyService,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    Ok(Json(state.service.renew(caller, renewal).await?))
}

/// The computer reports its proxy failing, at the generation it ran on.
/// Macro checks it at once; a failed check makes it bad and moves the agent
/// to another proxy, which its next renewal sees. A report for a lease the
/// agent no longer holds is ignored.
#[utoipa::path(
    post,
    tag = "team-agents",
    operation_id = "report_own_team_agent_browser_proxy_failed",
    path = "/team_agents/me/browser_network/failed",
    params(("x-macro-browser-network-key" = String, Header, description = "The computer's browser network key, issued with its enrollment")),
    request_body = ProxyFailed,
    responses(
        (status = 202),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn report_browser_proxy_failed_handler<S, Eas, Auth>(
    BrowserNetworkComputer(caller): BrowserNetworkComputer,
    State(state): State<BrowserNetworkRouterState<S, Eas, Auth>>,
    Json(failed): Json<ProxyFailed>,
) -> Result<StatusCode, TeamAgentApiError>
where
    S: BrowserProxyService,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    state.service.report_failed(caller, failed).await?;
    Ok(StatusCode::ACCEPTED)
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
