//! Axum router for project endpoints.

#[cfg(test)]
mod tests;

pub mod create_project;
pub mod delete_project;
pub mod edit_project;
pub mod get_batch_preview;
pub mod get_project;
pub mod get_projects;
pub mod project_permission;
pub mod revert_delete_project;
pub mod upload_folder;

use project_id::ProjectId;
use std::sync::Arc;

use axum::{
    Json, Router,
    body::Body,
    extract::{DefaultBodyLimit, FromRef, Path, State},
    http::{Request, StatusCode},
    middleware::{self, Next},
    response::IntoResponse,
};
use entity_access_core::ports::EntityAccessService;
use entity_registry_core::NonUserOwners;
use serde::Deserialize;
use shared_types::response::GenericErrorResponse;
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::MacroAuthorizationState,
};

use self::{
    create_project::create_project_handler,
    delete_project::{delete_project_handler, permanently_delete_project_handler},
    edit_project::edit_project_handler,
    get_batch_preview::get_batch_preview_handler,
    get_project::{get_project_content_handler, get_project_handler},
    get_projects::{get_pending_projects_handler, get_projects_handler},
    project_permission::{get_project_access_level_handler, get_project_permissions_handler},
    revert_delete_project::revert_delete_project_handler,
    upload_folder::{
        UPLOAD_FOLDER_MAX_BODY_BYTES, get_upload_extract_status_handler, mark_uploaded_handler,
        upload_extract_folder_handler, upload_folder_handler,
    },
};
use folder_core::{models::ProjectError, ports::ProjectService};

/// Router state containing project endpoint dependencies.
pub struct ProjectRouterState<T, Svc, Auth> {
    /// Project domain service.
    pub service: Arc<T>,
    /// Entity access service used by access extractors.
    pub access_service: Arc<Svc>,
    /// Request authorization state.
    pub authorization_state: MacroAuthorizationState<Auth>,
    /// Whether a team bot with no acting user may own what it creates.
    pub non_user_owners: NonUserOwners,
}

// A derived implementation would unnecessarily require all service types to be `Clone`.
impl<T, Svc, Auth> Clone for ProjectRouterState<T, Svc, Auth> {
    fn clone(&self) -> Self {
        Self {
            service: self.service.clone(),
            access_service: self.access_service.clone(),
            authorization_state: self.authorization_state.clone(),
            non_user_owners: self.non_user_owners,
        }
    }
}

impl<T, Svc, Auth> FromRef<ProjectRouterState<T, Svc, Auth>> for Arc<Svc> {
    fn from_ref(state: &ProjectRouterState<T, Svc, Auth>) -> Self {
        state.access_service.clone()
    }
}

impl<T, Svc, Auth> FromRef<ProjectRouterState<T, Svc, Auth>> for MacroAuthorizationState<Auth> {
    fn from_ref(state: &ProjectRouterState<T, Svc, Auth>) -> Self {
        state.authorization_state.clone()
    }
}

impl<T, Svc, Auth> FromRef<ProjectRouterState<T, Svc, Auth>> for NonUserOwners {
    fn from_ref(state: &ProjectRouterState<T, Svc, Auth>) -> Self {
        state.non_user_owners
    }
}

/// Project path parameters.
#[derive(Deserialize)]
pub struct Params {
    id: String,
}

struct ProjectApiError(ProjectError);

impl IntoResponse for ProjectApiError {
    fn into_response(self) -> axum::response::Response {
        let status = match &self.0 {
            ProjectError::NotFound(_) => StatusCode::NOT_FOUND,
            ProjectError::Unauthorized | ProjectError::UnauthorizedWithMessage(_) => {
                StatusCode::UNAUTHORIZED
            }
            ProjectError::Forbidden(_) => StatusCode::FORBIDDEN,
            ProjectError::BadRequest(_)
            | ProjectError::NameTooLong { .. }
            | ProjectError::CannotModifyDeleted
            | ProjectError::RecursiveNesting
            | ProjectError::NestingTooDeep { .. } => StatusCode::BAD_REQUEST,
            ProjectError::Conflict(_) => StatusCode::CONFLICT,
            ProjectError::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        };

        if status.is_server_error() {
            tracing::error!(error=?self.0, "project request failed");
        }

        let message = self.0.to_string();
        (
            status,
            Json(GenericErrorResponse {
                error: true,
                message,
            }),
        )
            .into_response()
    }
}

/// Build the project router.
pub fn projects_router<T, Svc, Auth, S>(state: ProjectRouterState<T, Svc, Auth>) -> Router<S>
where
    T: ProjectService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    S: Send + Sync + 'static,
{
    let project_routes = Router::new()
        .route(
            "/{id}",
            axum::routing::get(|state, user, access| async move {
                get_project_handler::<T, Svc, Auth>(state, user, access)
                    .await
                    .map_err(ProjectApiError)
            })
            .patch(|state, user, access, project, body| async move {
                edit_project_handler::<T, Svc, Auth>(state, user, access, project, body)
                    .await
                    .map_err(ProjectApiError)
            })
            .delete(|state, user, access, project| async move {
                delete_project_handler::<T, Svc, Auth>(state, user, access, project)
                    .await
                    .map_err(ProjectApiError)
            }),
        )
        .route(
            "/{id}/content",
            axum::routing::get(|state, user, access| async move {
                get_project_content_handler::<T, Svc, Auth>(state, user, access)
                    .await
                    .map_err(ProjectApiError)
            }),
        )
        .route(
            "/{id}/permissions",
            axum::routing::get(|state, user, access| async move {
                get_project_permissions_handler::<T, Svc, Auth>(state, user, access)
                    .await
                    .map_err(ProjectApiError)
            }),
        )
        .route(
            "/{id}/access_level",
            axum::routing::get(|state, user, access| async move {
                get_project_access_level_handler::<T, Svc, Auth>(state, user, access)
                    .await
                    .map_err(ProjectApiError)
            }),
        )
        .route(
            "/{id}/revert_delete",
            axum::routing::put(|state, access, project| async move {
                revert_delete_project_handler::<T, Svc, Auth>(state, access, project)
                    .await
                    .map_err(ProjectApiError)
            }),
        )
        .route(
            "/{id}/permanent",
            axum::routing::delete(|state, user, access, project| async move {
                permanently_delete_project_handler::<T, Svc, Auth>(state, user, access, project)
                    .await
                    .map_err(ProjectApiError)
            }),
        )
        .layer(middleware::from_fn_with_state(
            state.clone(),
            |state, params, request, next| async move {
                ensure_project_exists::<T, Svc, Auth>(state, params, request, next)
                    .await
                    .map_err(ProjectApiError)
            },
        ));

    Router::new()
        .merge(project_routes)
        .route(
            "/",
            axum::routing::get(|state, user| async move {
                get_projects_handler::<T, Svc, Auth>(state, user)
                    .await
                    .map_err(ProjectApiError)
            })
            .post(|state, principal, project| async move {
                create_project_handler::<T, Svc, Auth>(state, principal, project)
                    .await
                    .map_err(ProjectApiError)
            }),
        )
        .route(
            "/pending",
            axum::routing::get(|state, user| async move {
                get_pending_projects_handler::<T, Svc, Auth>(state, user)
                    .await
                    .map_err(ProjectApiError)
            }),
        )
        .route(
            "/preview",
            axum::routing::post(|state, user, request| async move {
                get_batch_preview_handler::<T, Svc, Auth>(state, user, request)
                    .await
                    .map_err(ProjectApiError)
            }),
        )
        .route(
            "/upload",
            axum::routing::post(|state, user, request| async move {
                upload_folder_handler::<T, Svc, Auth>(state, user, request)
                    .await
                    .map_err(ProjectApiError)
            }),
        )
        .route(
            "/upload_extract",
            axum::routing::post(|state, user, request| async move {
                upload_extract_folder_handler::<T, Svc, Auth>(state, user, request)
                    .await
                    .map_err(ProjectApiError)
            }),
        )
        .route(
            "/upload_extract/{request_id}",
            axum::routing::get(|state, user, params| async move {
                get_upload_extract_status_handler::<T, Svc, Auth>(state, user, params)
                    .await
                    .map_err(ProjectApiError)
            }),
        )
        .with_state(state)
}

/// Routes the bulk-upload extractor calls with whole folders, for the
/// internal router only. Registration takes a folder's full file list, so it
/// accepts bodies past axum's 2 MiB default.
pub fn internal_upload_router<T, Svc, Auth, S>(state: ProjectRouterState<T, Svc, Auth>) -> Router<S>
where
    T: ProjectService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    S: Send + Sync + 'static,
{
    Router::new()
        .route(
            "/upload",
            axum::routing::post(|state, user, request| async move {
                upload_folder_handler::<T, Svc, Auth>(state, user, request)
                    .await
                    .map_err(ProjectApiError)
            })
            .layer(DefaultBodyLimit::max(UPLOAD_FOLDER_MAX_BODY_BYTES)),
        )
        .route(
            "/mark_uploaded",
            axum::routing::post(|state, user, request| async move {
                mark_uploaded_handler::<T, Svc, Auth>(state, user, request)
                    .await
                    .map_err(ProjectApiError)
            }),
        )
        .with_state(state)
}

/// Load project context required by project access extractors.
#[tracing::instrument(skip(state, request, next), err)]
async fn ensure_project_exists<T, Svc, Auth>(
    State(state): State<ProjectRouterState<T, Svc, Auth>>,
    Path(Params { id }): Path<Params>,
    mut request: Request<Body>,
    next: Next,
) -> Result<axum::response::Response, ProjectError>
where
    T: ProjectService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let project = state
        .service
        .internal_get_basic_project(&ProjectId::from(&*id))
        .await?;
    request.extensions_mut().insert(project);
    Ok(next.run(request).await)
}
