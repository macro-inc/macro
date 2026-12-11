use axum::{
    Json,
    extract::State,
    response::{IntoResponse, Response},
};
use macro_authorization_core::ports::MacroAuthorizationService;
use model_error_response::ErrorResponse;
use permissions_types::share_permission::LinkShare;
use {
    entity_access_core::models::AdminTeamRole, entity_access_core::ports::EntityAccessService,
    entity_access_inbound::axum_extractors::MacroUserTeamExtractorV2,
};
use {
    macro_authorization_inbound::AnyPrincipal,
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::MacroAuthorizationRejection,
    macro_authorization_inbound::refuse_account_manager_principal,
};

use teams_core::{
    model::{PatchTeamRequest, TeamError},
    team_repo::TeamService,
};

use super::{TeamHttpError, TeamRouterState};

/// Why a team patch failed.
#[derive(Debug, thiserror::Error)]
pub enum PatchTeamHttpError {
    /// An account manager's credential asked to change members' roles.
    #[error(transparent)]
    Refused(#[from] MacroAuthorizationRejection),
    /// The team service failed.
    #[error(transparent)]
    Team(#[from] TeamHttpError<TeamError>),
}

impl IntoResponse for PatchTeamHttpError {
    fn into_response(self) -> Response {
        match self {
            Self::Refused(rejection) => rejection.into_response(),
            Self::Team(error) => error.into_response(),
        }
    }
}

/// Updates a team. Changing members' roles (`user_role_updates`) is refused
/// to an account manager's credential: promoting someone to admin outlasts
/// the manager's revocation. Its other fields stay open to it.
#[utoipa::path(
    patch,
    path = "/team",
    operation_id = "patch_team",
    request_body = PatchTeamRequest,
    responses(
        (status = 200),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
        (status = 503, body = ErrorResponse),
    ),
)]
#[tracing::instrument(skip_all, err)]
pub async fn handler<
    T: TeamService<stripe_sdk_types::StripeSdk>,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: MacroUserTeamExtractorV2<AdminTeamRole, Eas, Auth>,
    principal: MacroAuthorizationExtractor<Auth, AnyPrincipal>,
    State(state): State<TeamRouterState<T, Eas, Auth>>,
    Json(req): Json<PatchTeamRequest>,
) -> Result<(), PatchTeamHttpError> {
    // Roles, member CRM access and a public default link outlast an
    // account manager's access; renaming and the rest stay open to it.
    if req.user_role_updates.is_some()
        || req.member_crm_access.is_some()
        || matches!(req.default_link_share, Some(Some(LinkShare::Public)))
    {
        refuse_account_manager_principal(&principal.authorization)?;
    }
    state
        .service
        .patch_team(access.entity_access_receipt, &req)
        .await
        .map_err(TeamHttpError)?;
    Ok(())
}
