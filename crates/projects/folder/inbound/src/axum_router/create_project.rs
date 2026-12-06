//! Handler for creating projects.

use axum::{Json, extract::State};
use entity_registry_inbound::CreationPrincipalExtractor;
use macro_authorization_core::ports::MacroAuthorizationService;
use shared_types::project::{request::CreateProjectRequest, response::CreateProjectResponse};
use {
    entity_access_core::models::EditAccessLevel, entity_access_core::ports::EntityAccessService,
    entity_access_inbound::axum_extractors::ProjectBodyAccessLevelExtractorV2,
};

use super::ProjectRouterState;
use folder_core::{models::ProjectError, ports::ProjectService};

/// Create a project, optionally beneath an existing project.
#[utoipa::path(
    tag = "project",
    post,
    path = "/projects",
    request_body = CreateProjectRequest,
    responses(
        (status = 200, body = CreateProjectResponse),
        (status = 401, body = shared_types::response::GenericErrorResponse),
        (status = 500, body = shared_types::response::GenericErrorResponse),
    )
)]
#[tracing::instrument(skip(state, project), err)]
pub async fn create_project_handler<T, Svc, Auth>(
    State(state): State<ProjectRouterState<T, Svc, Auth>>,
    CreationPrincipalExtractor { principal, .. }: CreationPrincipalExtractor<Auth>,
    project: ProjectBodyAccessLevelExtractorV2<EditAccessLevel, CreateProjectRequest, Svc, Auth>,
) -> Result<Json<CreateProjectResponse>, ProjectError>
where
    T: ProjectService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let data = state
        .service
        .create_project(&principal, project.into_inner())
        .await?;

    Ok(Json(CreateProjectResponse { error: false, data }))
}
