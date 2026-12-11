use axum::extract::State;
use macro_authorization_core::ports::MacroAuthorizationService;
use model_error_response::ErrorResponse;
use {
    entity_access_core::models::OwnerTeamRole, entity_access_core::ports::EntityAccessService,
    entity_access_inbound::axum_extractors::MacroUserTeamExtractorV2,
};

use teams_core::{model::DeleteTeamError, team_repo::TeamService};

use super::TeamRouterState;

/// Deletes a team.
/// This will update all team members roles and cancel your subscription for the team.
/// This action is **irreversible** and you will not be able to recover the team afterwards.
#[utoipa::path(
    delete,
    path = "/team",
    operation_id = "delete_team",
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
    access: MacroUserTeamExtractorV2<OwnerTeamRole, Eas, Auth>,
    _holder: super::NotAccountManagerExtractor<Auth>,
    State(state): State<TeamRouterState<T, Eas, Auth>>,
) -> Result<(), crate::axum_router::TeamHttpError<DeleteTeamError>> {
    state
        .service
        .delete_team(access.entity_access_receipt)
        .await?;
    Ok(())
}
