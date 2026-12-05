//! Handler for batch project previews.

use axum::{Json, extract::State};
use entity_access_core::ports::EntityAccessService;
use shared_types::project::{
    request::GetBatchProjectPreviewRequest, response::GetBatchProjectPreviewResponse,
};
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::OptionalMacroAuthorizationExtractor,
    macro_authorization_inbound::UserOrInternalService,
};

use super::ProjectRouterState;
use folder_core::{models::ProjectError, ports::ProjectService};

/// Get previews for a batch of project IDs.
#[utoipa::path(
    tag = "project",
    post,
    path = "/projects/preview",
    operation_id = "get_batch_project_preview",
    responses(
        (status = 200, body = GetBatchProjectPreviewResponse),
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
    let user_id = user
        .authorization
        .as_ref()
        .and_then(|authorization| authorization.acting_user())
        .map(|user| user.macro_user_id.clone());
    let previews = state
        .service
        .get_batch_preview(user_id, request.project_ids)
        .await?;
    Ok(Json(GetBatchProjectPreviewResponse { previews }))
}
