use axum::extract::{Path, State};
use macro_authorization_core::ports::MacroAuthorizationService;
use macro_user_id::user_id::MacroUserIdStr;
use model_error_response::ErrorResponse;
use {
    entity_access_core::models::AdminTeamRole, entity_access_core::ports::EntityAccessService,
    entity_access_inbound::axum_extractors::MacroUserTeamExtractorV2,
};

use teams_core::{model::RemoveUserFromTeamError, team_repo::TeamService};

use super::TeamRouterState;

/// Path parameters for remove user endpoint.
#[derive(serde::Deserialize)]
pub struct Param {
    /// The ID of the user to remove.
    pub remove_user_id: MacroUserIdStr<'static>,
}

/// Removes a user from a team.
#[utoipa::path(
    delete,
    path = "/team/remove/{remove_user_id}",
    operation_id = "remove_user_from_team",
    params(
        ("remove_user_id" = String, Path, description = "The ID of the user to remove")
    ),
    responses(
        (status = 200),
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
    access: MacroUserTeamExtractorV2<AdminTeamRole, Eas, Auth>,
    _holder: super::NotAccountManagerExtractor<Auth>,
    State(state): State<TeamRouterState<T, Eas, Auth>>,
    Path(Param { remove_user_id }): Path<Param>,
) -> Result<(), crate::axum_router::TeamHttpError<RemoveUserFromTeamError>> {
    state
        .service
        .remove_user_from_team(access.entity_access_receipt, &remove_user_id)
        .await?;
    Ok(())
}
