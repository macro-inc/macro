use axum::{
    Json,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use macro_authorization_core::ports::MacroAuthorizationService;
use model_error_response::ErrorResponse;
use {
    entity_access_core::models::MemberTeamRole, entity_access_core::ports::EntityAccessService,
    entity_access_inbound::axum_extractors::OptionalMacroUserTeamExtractorV2,
};

use teams_core::{
    model::{TeamError, TeamWithMembers},
    team_repo::TeamService,
};

use super::TeamRouterState;

/// Gets a team by ID.
#[utoipa::path(
    get,
    path = "/team",
    operation_id = "get_team",
    responses(
        (status = 200, body = TeamWithMembers),
        (status = 204),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    ),
)]
#[tracing::instrument(skip_all, err)]
pub async fn handler<
    T: TeamService<stripe_sdk_types::StripeSdk>,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: OptionalMacroUserTeamExtractorV2<MemberTeamRole, Eas, Auth>,
    State(state): State<TeamRouterState<T, Eas, Auth>>,
) -> Result<Response, crate::axum_router::TeamHttpError<TeamError>> {
    let Some(receipt) = access.entity_access_receipt else {
        return Ok(StatusCode::NO_CONTENT.into_response());
    };
    let team = state.service.get_team(receipt).await?;
    Ok(Json(team).into_response())
}
