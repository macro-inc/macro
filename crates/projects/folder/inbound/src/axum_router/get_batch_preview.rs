//! Handler for batch project previews.

use axum::{Json, extract::State};
use entity_access_core::models::{AccessError, EntityType};
use entity_access_core::ports::EntityAccessService;
use entity_access_core::preview::{
    MAX_PREVIEW_IDS, PreviewCandidate, PreviewViewer, viewable_preview_ids,
};
use entity_access_inbound::preview::preview_viewer;
use shared_types::project::{
    ProjectPreview, ProjectPreviewData, WithProjectId, request::GetBatchProjectPreviewRequest,
    response::GetBatchProjectPreviewResponse,
};
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::OptionalMacroAuthorizationExtractor,
    macro_authorization_inbound::UserOrInternalService,
};

use super::ProjectRouterState;
use folder_core::{models::ProjectError, ports::ProjectService};

/// Get previews for a batch of project IDs.
// A preview describes only a project the caller may read; others come back as
// `no_access`, and a caller with no credential is never told which ids exist.
#[utoipa::path(
    tag = "project",
    post,
    path = "/projects/preview",
    operation_id = "get_batch_project_preview",
    responses(
        (status = 200, body = GetBatchProjectPreviewResponse),
        (status = 400, body = shared_types::response::GenericErrorResponse, description = "project_ids exceeds MAX_PREVIEW_IDS"),
        (status = 401, body = shared_types::response::GenericErrorResponse),
        (status = 500, body = shared_types::response::GenericErrorResponse),
    )
)]
#[tracing::instrument(
    skip(state, user, request),
    fields(actor = tracing::field::Empty),
    err
)]
pub async fn get_batch_preview_handler<T, Svc, Auth>(
    State(state): State<ProjectRouterState<T, Svc, Auth>>,
    user: OptionalMacroAuthorizationExtractor<Auth, UserOrInternalService>,
    Json(request): Json<GetBatchProjectPreviewRequest>,
) -> Result<Json<GetBatchProjectPreviewResponse>, ProjectError>
where
    T: ProjectService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    if let Some(actor) = user.acting_entity() {
        tracing::Span::current().record("actor", tracing::field::display(actor));
    }
    if request.project_ids.len() > MAX_PREVIEW_IDS {
        return Err(ProjectError::BadRequest(format!(
            "project_ids exceeds maximum batch size of {MAX_PREVIEW_IDS}"
        )));
    }
    let viewer = preview_viewer(user.authorization.as_ref());
    let user_id = match viewer {
        PreviewViewer::User(user_id) => Some(user_id.clone()),
        PreviewViewer::Internal | PreviewViewer::Anonymous => None,
    };
    let previews = state
        .service
        .get_batch_preview(user_id, request.project_ids)
        .await?;
    let previews = viewable_previews(state.access_service.as_ref(), viewer, previews)
        .await
        .map_err(|error| {
            tracing::error!(error = ?error, "unable to check project preview access");
            ProjectError::Internal(anyhow::anyhow!("unable to get project previews"))
        })?;
    Ok(Json(GetBatchProjectPreviewResponse { previews }))
}

/// Each looked-up project's preview, as `viewer` may see it. A caller with no
/// credential sees a public project's path as the project alone, never the
/// names of the folders above it.
async fn viewable_previews<S: EntityAccessService>(
    access: &S,
    viewer: PreviewViewer<'_>,
    previews: Vec<ProjectPreview>,
) -> Result<Vec<ProjectPreview>, AccessError> {
    let viewable = {
        let candidates: Vec<PreviewCandidate<'_>> = previews
            .iter()
            .filter_map(|preview| match preview {
                ProjectPreview::Access(data) => Some(PreviewCandidate {
                    entity_id: &data.id,
                    owner: Some(data.owner.clone()),
                }),
                ProjectPreview::NoAccess(_) | ProjectPreview::DoesNotExist(_) => None,
            })
            .collect();
        viewable_preview_ids(access, viewer, EntityType::Project, &candidates).await?
    };
    let sees_missing = viewer.sees_missing_items();

    Ok(previews
        .into_iter()
        .map(|preview| match preview {
            ProjectPreview::Access(data) if viewable.contains(&data.id) => {
                ProjectPreview::Access(with_visible_path(viewer, data))
            }
            ProjectPreview::Access(data) => ProjectPreview::NoAccess(WithProjectId { id: data.id }),
            ProjectPreview::DoesNotExist(missing) if sees_missing => {
                ProjectPreview::DoesNotExist(missing)
            }
            ProjectPreview::NoAccess(project) | ProjectPreview::DoesNotExist(project) => {
                ProjectPreview::NoAccess(project)
            }
        })
        .collect())
}

/// `data` with its path cut to the project itself for a caller with no
/// credential. Signed-in readers keep the folders above it, which breadcrumbs
/// show; they are not checked one by one.
fn with_visible_path(
    viewer: PreviewViewer<'_>,
    mut data: ProjectPreviewData,
) -> ProjectPreviewData {
    if matches!(viewer, PreviewViewer::Anonymous) {
        data.path = vec![data.name.clone()];
    }
    data
}
