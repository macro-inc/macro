//! Handlers for listing projects.

use axum::{Json, extract::State};
use entity_access_core::ports::EntityAccessService;
use shared_types::{project::response::GetProjectsResponse, response::TypedSuccessResponse};
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::UserOrInternal,
};

use super::ProjectRouterState;
use folder_core::{models::ProjectError, ports::ProjectService};

/// Successful pending-project list response.
pub type PendingProjectsResponse = TypedSuccessResponse<Vec<shared_types::project::PendingProject>>;

/// List projects visible to the authenticated user.
#[utoipa::path(
    tag = "project",
    get,
    path = "/projects",
    responses(
        (status = 200, body = GetProjectsResponse),
        (status = 401, body = shared_types::response::GenericErrorResponse),
        (status = 500, body = shared_types::response::GenericErrorResponse),
    )
)]
#[tracing::instrument(
    skip(state, user),
    fields(user_id = ?user.authorization.user.macro_user_id),
    err
)]
pub async fn get_projects_handler<T, Svc, Auth>(
    State(state): State<ProjectRouterState<T, Svc, Auth>>,
    user: MacroAuthorizationExtractor<Auth, UserOrInternal>,
) -> Result<Json<GetProjectsResponse>, ProjectError>
where
    T: ProjectService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let projects = state
        .service
        .list_projects(user.authorization.user.macro_user_id.clone())
        .await?;
    Ok(Json(GetProjectsResponse {
        error: false,
        data: projects,
    }))
}

/// List pending root projects owned by the authenticated user.
#[utoipa::path(
    tag = "project",
    get,
    path = "/projects/pending",
    responses(
        (status = 200, body = inline(PendingProjectsResponse)),
        (status = 401, body = shared_types::response::GenericErrorResponse),
        (status = 500, body = shared_types::response::GenericErrorResponse),
    )
)]
#[tracing::instrument(
    skip(state, user),
    fields(user_id = ?user.authorization.user.macro_user_id),
    err
)]
pub async fn get_pending_projects_handler<T, Svc, Auth>(
    State(state): State<ProjectRouterState<T, Svc, Auth>>,
    user: MacroAuthorizationExtractor<Auth, UserOrInternal>,
) -> Result<Json<PendingProjectsResponse>, ProjectError>
where
    T: ProjectService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let projects = state
        .service
        .list_pending_projects(user.authorization.user.macro_user_id.clone())
        .await?;
    Ok(Json(PendingProjectsResponse {
        error: false,
        data: projects,
    }))
}
