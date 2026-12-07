//! An agent teammate's read of its own costs, nested at `/team_agents` in
//! the auth service next to [`super::axum_router::team_agents_router`].
//! Tested with the other routes in `axum_router/test.rs`.

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{FromRef, State},
    routing::get,
};
use entity_access_core::{models::MemberTeamRole, ports::EntityAccessService};
use entity_access_inbound::axum_extractors::MacroUserTeamExtractorV2;
use macro_authorization_core::ports::MacroAuthorizationService;
use macro_authorization_inbound::MacroAuthorizationState;
use model_error_response::ErrorResponse;

use crate::axum_router::TeamAgentApiError;
use team_agents_core::own_costs::{TeamAgentOwnCostReads, TeamAgentOwnCosts};

/// Router state.
pub struct TeamAgentOwnCostsRouterState<Reads, Eas, Auth> {
    /// The agent's own costs.
    pub service: Arc<Reads>,
    /// The entity access service, for team role checks.
    pub entity_access_service: Arc<Eas>,
    /// State for request authorization.
    pub authorization_state: MacroAuthorizationState<Auth>,
}

impl<Reads, Eas, Auth> Clone for TeamAgentOwnCostsRouterState<Reads, Eas, Auth> {
    fn clone(&self) -> Self {
        Self {
            service: self.service.clone(),
            entity_access_service: self.entity_access_service.clone(),
            authorization_state: self.authorization_state.clone(),
        }
    }
}

impl<Reads, Eas, Auth> FromRef<TeamAgentOwnCostsRouterState<Reads, Eas, Auth>> for Arc<Eas> {
    fn from_ref(state: &TeamAgentOwnCostsRouterState<Reads, Eas, Auth>) -> Self {
        state.entity_access_service.clone()
    }
}

impl<Reads, Eas, Auth> FromRef<TeamAgentOwnCostsRouterState<Reads, Eas, Auth>>
    for MacroAuthorizationState<Auth>
{
    fn from_ref(state: &TeamAgentOwnCostsRouterState<Reads, Eas, Auth>) -> Self {
        state.authorization_state.clone()
    }
}

/// `GET /me/costs`: the calling agent's own costs.
pub fn team_agent_own_costs_router<Reads, Eas, Auth, T>(
    state: TeamAgentOwnCostsRouterState<Reads, Eas, Auth>,
) -> Router<T>
where
    Reads: TeamAgentOwnCostReads,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
    T: Send + Sync + 'static,
{
    Router::new()
        .route(
            "/me/costs",
            get(get_own_team_agent_costs_handler::<Reads, Eas, Auth>),
        )
        .with_state(state)
}

/// What the calling agent cost today, over the last 7 and the last 30 UTC
/// days, and on each of those days: all its model usage at provider cost,
/// in cents, and the part counted against the AI allowance. With its own
/// credential, and only its own record: 404 for an account that isn't an
/// agent of its team.
#[utoipa::path(
    get,
    tag = "team-agents",
    operation_id = "get_own_team_agent_costs",
    path = "/team_agents/me/costs",
    responses(
        (status = 200, body = TeamAgentOwnCosts),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn get_own_team_agent_costs_handler<Reads, Eas, Auth>(
    access: MacroUserTeamExtractorV2<MemberTeamRole, Eas, Auth>,
    State(state): State<TeamAgentOwnCostsRouterState<Reads, Eas, Auth>>,
) -> Result<Json<TeamAgentOwnCosts>, TeamAgentApiError>
where
    Reads: TeamAgentOwnCostReads,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    Ok(Json(
        state
            .service
            .own_costs(access.entity_access_receipt)
            .await?,
    ))
}
