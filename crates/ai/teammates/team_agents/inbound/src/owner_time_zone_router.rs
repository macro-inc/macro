//! An agent teammate's read of its owner's time zone, nested at `/team_agents` in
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
use team_agents_core::owner_time_zone::{OwnerTimeZone, TeamAgentOwnerTimeZoneReads};

/// Router state.
pub struct TeamAgentOwnerTimeZoneRouterState<Reads, Eas, Auth> {
    /// The agent's read of its owner's zone.
    pub service: Arc<Reads>,
    /// The entity access service, for team role checks.
    pub entity_access_service: Arc<Eas>,
    /// State for request authorization.
    pub authorization_state: MacroAuthorizationState<Auth>,
}

impl<Reads, Eas, Auth> Clone for TeamAgentOwnerTimeZoneRouterState<Reads, Eas, Auth> {
    fn clone(&self) -> Self {
        Self {
            service: self.service.clone(),
            entity_access_service: self.entity_access_service.clone(),
            authorization_state: self.authorization_state.clone(),
        }
    }
}

impl<Reads, Eas, Auth> FromRef<TeamAgentOwnerTimeZoneRouterState<Reads, Eas, Auth>> for Arc<Eas> {
    fn from_ref(state: &TeamAgentOwnerTimeZoneRouterState<Reads, Eas, Auth>) -> Self {
        state.entity_access_service.clone()
    }
}

impl<Reads, Eas, Auth> FromRef<TeamAgentOwnerTimeZoneRouterState<Reads, Eas, Auth>>
    for MacroAuthorizationState<Auth>
{
    fn from_ref(state: &TeamAgentOwnerTimeZoneRouterState<Reads, Eas, Auth>) -> Self {
        state.authorization_state.clone()
    }
}

/// `GET /me/owner_time_zone`: the calling agent's owner's time zone.
pub fn team_agent_owner_time_zone_router<Reads, Eas, Auth, T>(
    state: TeamAgentOwnerTimeZoneRouterState<Reads, Eas, Auth>,
) -> Router<T>
where
    Reads: TeamAgentOwnerTimeZoneReads,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
    T: Send + Sync + 'static,
{
    Router::new()
        .route(
            "/me/owner_time_zone",
            get(get_team_agent_owner_time_zone_handler::<Reads, Eas, Auth>),
        )
        .with_state(state)
}

/// The time zone of the calling agent's owner (who invited it, or its
/// team's owner once that account is gone), as Macro resolves a person's
/// zone: their calendar settings' default, else their primary calendar's;
/// `timeZone` is `null` when neither names one. With its own credential:
/// 404 for an account that isn't an agent of its team.
#[utoipa::path(
    get,
    tag = "team-agents",
    operation_id = "get_team_agent_owner_time_zone",
    path = "/team_agents/me/owner_time_zone",
    responses(
        (status = 200, body = OwnerTimeZone),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn get_team_agent_owner_time_zone_handler<Reads, Eas, Auth>(
    access: MacroUserTeamExtractorV2<MemberTeamRole, Eas, Auth>,
    State(state): State<TeamAgentOwnerTimeZoneRouterState<Reads, Eas, Auth>>,
) -> Result<Json<OwnerTimeZone>, TeamAgentApiError>
where
    Reads: TeamAgentOwnerTimeZoneReads,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    Ok(Json(
        state
            .service
            .owner_time_zone(access.entity_access_receipt)
            .await?,
    ))
}
