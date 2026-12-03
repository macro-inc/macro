use axum::{Json, extract::State};
use entity_access_core::ports::EntityAccessService;
use model_error_response::ErrorResponse;
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::UserOrInternal,
};

use teams_core::{
    model::{Team, TeamError},
    team_repo::TeamService,
};

use super::TeamRouterState;

/// Gets all teams for the authenticated user.
#[utoipa::path(
    get,
    path = "/team/user",
    operation_id = "get_user_teams",
    responses(
        (status = 200, body = Vec<Team>),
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
) -> Result<Json<Vec<Team>>, crate::axum_router::TeamHttpError<TeamError>> {
    let teams = state
        .service
        .get_user_teams(&authorization.authorization.user.macro_user_id)
        .await?;
    Ok(Json(teams))
}
