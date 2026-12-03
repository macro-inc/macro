//! Handlers for project permissions and caller access levels.

use axum::{Json, extract::State};
use permissions_types::share_permission::{SharePermissionV2, access_level::AccessLevel};
use {
    entity_access_core::models::OwnerAccessLevel, entity_access_core::models::ViewAccessLevel,
    entity_access_core::ports::EntityAccessService,
    entity_access_inbound::axum_extractors::ProjectAccessLevelExtractor,
};
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::UserOrInternal,
};

use super::ProjectRouterState;
use folder_core::{models::ProjectError, ports::ProjectService};

/// Get a project's share permissions.
#[utoipa::path(
    tag = "project",
    get,
    path = "/projects/{id}/permissions",
    operation_id = "get_project_permissions_v2",
    params(("id" = String, Path, description = "ID of the project")),
    responses(
        (status = 200, body = SharePermissionV2),
        (status = 404, body = shared_types::response::GenericErrorResponse),
        (status = 500, body = shared_types::response::GenericErrorResponse),
    )
)]
#[tracing::instrument(
    skip(state, user, access),
    fields(user_id = ?user.authorization.user.macro_user_id),
    err
)]
pub async fn get_project_permissions_handler<T, Svc, Auth>(
    State(state): State<ProjectRouterState<T, Svc, Auth>>,
    user: MacroAuthorizationExtractor<Auth, UserOrInternal>,
    access: ProjectAccessLevelExtractor<OwnerAccessLevel, Svc, Auth>,
) -> Result<Json<SharePermissionV2>, ProjectError>
where
    T: ProjectService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let permissions = state
        .service
        .get_project_permissions(access.entity_access_receipt)
        .await?;
    Ok(Json(permissions))
}

/// Get the caller's project access level.
#[utoipa::path(
    tag = "project",
    get,
    path = "/projects/{id}/access_level",
    operation_id = "get_project_user_access_level",
    params(("id" = String, Path, description = "ID of the project")),
    responses(
        (status = 200, body = AccessLevel),
        (status = 401, body = shared_types::response::GenericErrorResponse),
        (status = 404, body = shared_types::response::GenericErrorResponse),
        (status = 500, body = shared_types::response::GenericErrorResponse),
    )
)]
#[tracing::instrument(
    skip(state, user, access),
    fields(user_id = ?user.authorization.user.macro_user_id),
    err
)]
pub async fn get_project_access_level_handler<T, Svc, Auth>(
    State(state): State<ProjectRouterState<T, Svc, Auth>>,
    user: MacroAuthorizationExtractor<Auth, UserOrInternal>,
    access: ProjectAccessLevelExtractor<ViewAccessLevel, Svc, Auth>,
) -> Result<Json<AccessLevel>, ProjectError>
where
    T: ProjectService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let access_level = state
        .service
        .get_project_access_level(access.entity_access_receipt)
        .await?;
    Ok(Json(access_level))
}
