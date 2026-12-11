//! Handler for editing projects.

use axum::{Extension, Json, extract::State};
use shared_types::{
    project::{BasicProject, request::PatchProjectRequestV2},
    response::{GenericSuccessResponse, SuccessResponse},
};
use {
    entity_access_core::models::EditAccessLevel, entity_access_core::ports::EntityAccessService,
    entity_access_inbound::axum_extractors::ProjectAccessLevelExtractor,
    entity_access_inbound::axum_extractors::ProjectBodyAccessLevelExtractorV2,
};
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::UserOrInternal,
};

use super::ProjectRouterState;
use folder_core::{models::ProjectError, ports::ProjectService};

/// Edit project metadata and sharing settings.
#[utoipa::path(
    tag = "project",
    patch,
    operation_id = "edit_project_v2",
    path = "/v2/projects/{id}",
    params(("id" = String, Path, description = "ID of the project")),
    request_body = PatchProjectRequestV2,
    responses(
        (status = 200, body = SuccessResponse),
        (status = 401, body = shared_types::response::GenericErrorResponse),
        (status = 500, body = shared_types::response::GenericErrorResponse),
    )
)]
#[tracing::instrument(
    skip(state, user, access, project, body),
    fields(user_id = ?user.authorization.user.macro_user_id),
    err
)]
pub async fn edit_project_handler<T, Svc, Auth>(
    State(state): State<ProjectRouterState<T, Svc, Auth>>,
    user: MacroAuthorizationExtractor<Auth, UserOrInternal>,
    access: ProjectAccessLevelExtractor<EditAccessLevel, Svc, Auth>,
    project: Extension<BasicProject>,
    body: ProjectBodyAccessLevelExtractorV2<EditAccessLevel, PatchProjectRequestV2, Svc, Auth>,
) -> Result<Json<SuccessResponse>, ProjectError>
where
    T: ProjectService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let body = body.into_inner();
    // A scoped session shares nothing; this route's path can't say whether
    // its body does.
    agent_attribution::context::refuse_sharing(body.share_permission.is_some())
        .map_err(|refused| ProjectError::Forbidden(refused.to_string()))?;
    // A public link reaches the whole folder, outlasts an account manager's
    // access and reaches anybody.
    if body
        .share_permission
        .as_ref()
        .is_some_and(|share| share.opens_public_link())
    {
        macro_authorization_inbound::refuse_account_manager(&user.authorization.user)
            .map_err(|refused| ProjectError::Forbidden(refused.message.into_owned()))?;
    }
    state
        .service
        .edit_project(access.entity_access_receipt, project.0, body)
        .await?;

    Ok(Json(SuccessResponse {
        error: false,
        data: GenericSuccessResponse::default(),
    }))
}
