use super::TeamHttpError;
use axum::{
    Json,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use model_error_response::ErrorResponse;
use {
    entity_access_core::models::AdminTeamRole, entity_access_core::models::MemberTeamRole,
    entity_access_core::ports::EntityAccessService,
    entity_access_inbound::axum_extractors::MacroUserTeamExtractorV2,
};
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::NotAccountManager, macro_authorization_inbound::UserOrInternal,
};

use teams_core::{
    model::{
        JoinTeamByInviteLinkError, JoinTeamByInviteLinkOutcome, JoinTeamDirectlyError,
        ManageTeamInviteLinkError, TeamError, TeamInviteLinkTeam, TeamInviteLinkToken,
    },
    team_repo::{TeamInviteLinkService, TeamService},
};

use super::TeamRouterState;

/// The caller's team invite link.
#[derive(serde::Serialize, utoipa::ToSchema)]
pub struct TeamInviteLinkResponse {
    /// The link's token, or null when the team has no invite link.
    pub token: Option<TeamInviteLinkToken>,
}

/// A newly created team invite link.
#[derive(serde::Serialize, utoipa::ToSchema)]
pub struct CreatedTeamInviteLinkResponse {
    /// The new link's token. Any previous link stops working.
    pub token: TeamInviteLinkToken,
}

/// The result of opening a team invite link.
#[derive(serde::Serialize, utoipa::ToSchema)]
pub struct JoinTeamByInviteLinkResponse {
    /// The team the link joins.
    pub team_id: uuid::Uuid,
    /// True when the user was already on the team and nothing changed.
    pub already_member: bool,
}

/// Identifies an invite link. The token travels in the body, not the path, so
/// request spans and access logs that record the path never see it.
#[derive(serde::Deserialize, utoipa::ToSchema)]
pub struct TeamInviteLinkTokenRequest {
    /// The invite link's token.
    pub token: TeamInviteLinkToken,
}

impl IntoResponse for TeamHttpError<ManageTeamInviteLinkError> {
    fn into_response(self) -> Response {
        let error = self.0;
        match error {
            ManageTeamInviteLinkError::NonAdminInvitesDisabled
            | ManageTeamInviteLinkError::ResetRequiresAdmin => (
                StatusCode::FORBIDDEN,
                Json(ErrorResponse {
                    message: error.to_string().into(),
                }),
            )
                .into_response(),
            ManageTeamInviteLinkError::TeamError(e) => TeamHttpError(e).into_response(),
        }
    }
}

impl IntoResponse for TeamHttpError<JoinTeamByInviteLinkError> {
    fn into_response(self) -> Response {
        let error = self.0;
        match error {
            JoinTeamByInviteLinkError::LinkNotFound => (
                StatusCode::NOT_FOUND,
                Json(ErrorResponse {
                    message: error.to_string().into(),
                }),
            )
                .into_response(),
            JoinTeamByInviteLinkError::AlreadyInAnotherTeam => (
                StatusCode::CONFLICT,
                Json(ErrorResponse {
                    message: error.to_string().into(),
                }),
            )
                .into_response(),
            JoinTeamByInviteLinkError::TeamError(e)
            | JoinTeamByInviteLinkError::JoinError(JoinTeamDirectlyError::TeamError(e)) => {
                TeamHttpError(e).into_response()
            }
            JoinTeamByInviteLinkError::JoinError(JoinTeamDirectlyError::JoinTeamError(e)) => {
                TeamHttpError(e).into_response()
            }
            JoinTeamByInviteLinkError::JoinError(JoinTeamDirectlyError::AlreadyMember) => (
                StatusCode::CONFLICT,
                Json(ErrorResponse {
                    message: error.to_string().into(),
                }),
            )
                .into_response(),
        }
    }
}

/// Gets the team's invite link. Anyone who may invite people to the team may
/// see it.
#[utoipa::path(
    get,
    path = "/team/invite-link",
    operation_id = "get_team_invite_link",
    responses(
        (status = 200, body = TeamInviteLinkResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    ),
)]
#[tracing::instrument(skip_all, err)]
pub async fn get_handler<
    T: TeamService<stripe_sdk_types::StripeSdk> + TeamInviteLinkService,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: MacroUserTeamExtractorV2<MemberTeamRole, Eas, Auth>,
    State(state): State<TeamRouterState<T, Eas, Auth>>,
) -> Result<
    Json<TeamInviteLinkResponse>,
    crate::axum_router::TeamHttpError<ManageTeamInviteLinkError>,
> {
    let token = state
        .service
        .get_team_invite_link(access.entity_access_receipt)
        .await?;
    Ok(Json(TeamInviteLinkResponse { token }))
}

/// Creates the team's invite link, replacing any existing one. Anyone who may
/// invite people may create the first link; replacing one requires a team
/// admin or owner.
#[utoipa::path(
    post,
    path = "/team/invite-link",
    operation_id = "create_team_invite_link",
    responses(
        (status = 201, body = CreatedTeamInviteLinkResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    ),
)]
#[tracing::instrument(skip_all, err)]
pub async fn create_handler<
    T: TeamService<stripe_sdk_types::StripeSdk> + TeamInviteLinkService,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: MacroUserTeamExtractorV2<MemberTeamRole, Eas, Auth>,
    _holder: super::NotAccountManagerExtractor<Auth>,
    State(state): State<TeamRouterState<T, Eas, Auth>>,
) -> Result<
    (StatusCode, Json<CreatedTeamInviteLinkResponse>),
    crate::axum_router::TeamHttpError<ManageTeamInviteLinkError>,
> {
    let token = state
        .service
        .create_team_invite_link(access.entity_access_receipt)
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(CreatedTeamInviteLinkResponse { token }),
    ))
}

/// Turns off the team's invite link. Requires a team admin or owner.
#[utoipa::path(
    delete,
    path = "/team/invite-link",
    operation_id = "delete_team_invite_link",
    responses(
        (status = 204),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    ),
)]
#[tracing::instrument(skip_all, err)]
pub async fn delete_handler<
    T: TeamService<stripe_sdk_types::StripeSdk> + TeamInviteLinkService,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: MacroUserTeamExtractorV2<AdminTeamRole, Eas, Auth>,
    State(state): State<TeamRouterState<T, Eas, Auth>>,
) -> Result<StatusCode, crate::axum_router::TeamHttpError<TeamError>> {
    state
        .service
        .delete_team_invite_link(access.entity_access_receipt)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Gets the team an invite link joins, so the user can see it before joining.
#[utoipa::path(
    post,
    path = "/team/invite-link/team",
    operation_id = "get_team_by_invite_link",
    request_body = TeamInviteLinkTokenRequest,
    responses(
        (status = 200, body = TeamInviteLinkTeam),
        (status = 401, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    ),
)]
#[tracing::instrument(skip_all, err)]
pub async fn get_team_handler<
    T: TeamService<stripe_sdk_types::StripeSdk> + TeamInviteLinkService,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    State(state): State<TeamRouterState<T, Eas, Auth>>,
    _authorization: MacroAuthorizationExtractor<Auth, UserOrInternal>,
    Json(TeamInviteLinkTokenRequest { token }): Json<TeamInviteLinkTokenRequest>,
) -> Result<Json<TeamInviteLinkTeam>, crate::axum_router::TeamHttpError<JoinTeamByInviteLinkError>>
{
    let team = state.service.get_team_by_invite_link(&token).await?;
    Ok(Json(team))
}

/// Joins the team an invite link belongs to.
#[utoipa::path(
    post,
    path = "/team/invite-link/join",
    operation_id = "join_team_by_invite_link",
    request_body = TeamInviteLinkTokenRequest,
    responses(
        (status = 200, body = JoinTeamByInviteLinkResponse),
        (status = 401, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 409, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    ),
)]
#[tracing::instrument(skip_all, err)]
pub async fn join_handler<
    T: TeamService<stripe_sdk_types::StripeSdk> + TeamInviteLinkService,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    State(state): State<TeamRouterState<T, Eas, Auth>>,
    authorization: MacroAuthorizationExtractor<Auth, NotAccountManager<UserOrInternal>>,
    Json(TeamInviteLinkTokenRequest { token }): Json<TeamInviteLinkTokenRequest>,
) -> Result<
    Json<JoinTeamByInviteLinkResponse>,
    crate::axum_router::TeamHttpError<JoinTeamByInviteLinkError>,
> {
    let outcome = state
        .service
        .join_team_by_invite_link(&token, &authorization.authorization.user.macro_user_id)
        .await?;
    Ok(Json(JoinTeamByInviteLinkResponse {
        team_id: outcome.team_id(),
        already_member: matches!(outcome, JoinTeamByInviteLinkOutcome::AlreadyMember { .. }),
    }))
}
