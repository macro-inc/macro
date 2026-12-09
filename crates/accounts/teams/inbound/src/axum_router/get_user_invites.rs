use axum::{Json, extract::State};
use entity_access_core::ports::EntityAccessService;
use model_error_response::ErrorResponse;
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::UserOrInternal,
};

use teams_core::{
    model::{TeamError, TeamInviteDetails},
    team_repo::TeamService,
};

use super::TeamRouterState;

/// Response containing a list of team invites
#[derive(serde::Serialize, utoipa::ToSchema)]
pub struct TeamInvitesResponse {
    /// The invites
    pub invites: Vec<TeamInviteDetails>,
}

/// Gets all of a user's invitations.
#[utoipa::path(
    get,
    path = "/team/user/invites",
    operation_id = "get_user_invites",
    responses(
        (status = 200, body = TeamInvitesResponse),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    ),
)]
#[tracing::instrument(skip_all, err)]
pub async fn handler<
    T: TeamService<stripe_sdk_types::StripeSdk>,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    State(state): State<TeamRouterState<T, Eas, Auth>>,
    authorization: MacroAuthorizationExtractor<Auth, UserOrInternal>,
) -> Result<Json<TeamInvitesResponse>, crate::axum_router::TeamHttpError<TeamError>> {
    let invites = state
        .service
        .get_user_invites(&authorization.authorization.user.macro_user_id)
        .await?;
    Ok(Json(TeamInvitesResponse { invites }))
}
