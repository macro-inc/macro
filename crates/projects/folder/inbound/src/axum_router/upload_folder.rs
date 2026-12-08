//! Handlers for project folder uploads.

use axum::{
    Json,
    extract::{Path, State},
};
use bulk_upload_types::{
    MarkProjectUploadedRequest, MarkProjectUploadedResponse, UploadExtractFolderRequest,
    UploadExtractFolderResponseData, UploadExtractStatusResponseData,
};
use project_id::ProjectId;
use serde::Deserialize;
use shared_types::{
    folder::{UploadFolderRequest, UploadFolderResponseData},
    response::TypedSuccessResponse,
};
use {
    entity_access_core::models::EditAccessLevel, entity_access_core::models::EntityType,
    entity_access_core::ports::EntityAccessService,
};
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::UserOrInternal, macro_authorization_inbound::UserOrInternalCaller,
};

use super::ProjectRouterState;
use folder_core::{models::ProjectError, ports::ProjectService};

/// The extractor registers a whole folder in one request; 10,000 files with
/// realistic names and paths run past axum's 2 MiB default body limit.
pub const UPLOAD_FOLDER_MAX_BODY_BYTES: usize = 32 * 1024 * 1024;

/// Successful folder-upload response.
pub type UploadFolderResponse = TypedSuccessResponse<UploadFolderResponseData>;

/// Successful upload-extract response.
pub type UploadExtractFolderResponse = TypedSuccessResponse<UploadExtractFolderResponseData>;

/// Successful upload-extract status response.
pub type UploadExtractStatusResponse = TypedSuccessResponse<UploadExtractStatusResponseData>;

/// Path parameters naming an upload-extract request.
#[derive(Deserialize)]
pub struct UploadExtractParams {
    request_id: String,
}

/// Upload a folder tree and create its upload destinations.
#[utoipa::path(
    post,
    path = "/projects/upload",
    responses(
        (status = 200, body = inline(UploadFolderResponse)),
        (status = 401, body = shared_types::response::GenericErrorResponse),
        (status = 404, body = shared_types::response::GenericErrorResponse),
        (status = 500, body = shared_types::response::GenericErrorResponse),
    )
)]
#[tracing::instrument(
    skip(state, user, request),
    fields(user_id = %user.authorization.user.macro_user_id),
    err
)]
pub async fn upload_folder_handler<T, Svc, Auth>(
    State(state): State<ProjectRouterState<T, Svc, Auth>>,
    user: MacroAuthorizationExtractor<Auth, UserOrInternal>,
    Json(request): Json<UploadFolderRequest>,
) -> Result<Json<UploadFolderResponse>, ProjectError>
where
    T: ProjectService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    ensure_parent_edit_access(&state, &user, request.parent_id.as_deref()).await?;
    let data = state
        .service
        .upload_folder(
            user.authorization.user.macro_user_id.clone(),
            user.authorization.caller == UserOrInternalCaller::Internal,
            request,
        )
        .await?;

    Ok(Json(UploadFolderResponse { error: false, data }))
}

/// Create a request for extracting an uploaded folder archive.
#[utoipa::path(
    tag = "project",
    post,
    path = "/projects/upload_extract",
    responses(
        (status = 200, body = inline(UploadExtractFolderResponse)),
        (status = 401, body = shared_types::response::GenericErrorResponse),
        (status = 404, body = shared_types::response::GenericErrorResponse),
        (status = 500, body = shared_types::response::GenericErrorResponse),
    )
)]
#[tracing::instrument(
    skip(state, user, request),
    fields(user_id = %user.authorization.user.macro_user_id),
    err
)]
pub async fn upload_extract_folder_handler<T, Svc, Auth>(
    State(state): State<ProjectRouterState<T, Svc, Auth>>,
    user: MacroAuthorizationExtractor<Auth, UserOrInternal>,
    Json(request): Json<UploadExtractFolderRequest>,
) -> Result<Json<UploadExtractFolderResponse>, ProjectError>
where
    T: ProjectService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    ensure_parent_edit_access(&state, &user, request.parent_id.as_deref()).await?;
    let data = state
        .service
        .create_upload_extract_request(user.authorization.user.macro_user_id.clone(), request)
        .await?;

    Ok(Json(UploadExtractFolderResponse { error: false, data }))
}

/// Where the caller's folder upload stands, so the uploader can follow it to
/// the end even when a websocket update is missed.
#[utoipa::path(
    tag = "project",
    get,
    path = "/projects/upload_extract/{request_id}",
    params(("request_id" = String, Path, description = "The upload request id")),
    responses(
        (status = 200, body = inline(UploadExtractStatusResponse)),
        (status = 401, body = shared_types::response::GenericErrorResponse),
        (status = 404, body = shared_types::response::GenericErrorResponse),
        (status = 500, body = shared_types::response::GenericErrorResponse),
    )
)]
#[tracing::instrument(
    skip(state, user),
    fields(user_id = %user.authorization.user.macro_user_id),
    err
)]
pub async fn get_upload_extract_status_handler<T, Svc, Auth>(
    State(state): State<ProjectRouterState<T, Svc, Auth>>,
    user: MacroAuthorizationExtractor<Auth, UserOrInternal>,
    Path(UploadExtractParams { request_id }): Path<UploadExtractParams>,
) -> Result<Json<UploadExtractStatusResponse>, ProjectError>
where
    T: ProjectService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let data = state
        .service
        .get_upload_extract_status(user.authorization.user.macro_user_id.clone(), &request_id)
        .await?;

    Ok(Json(UploadExtractStatusResponse { error: false, data }))
}

async fn ensure_parent_edit_access<T, Svc, Auth>(
    state: &ProjectRouterState<T, Svc, Auth>,
    user: &MacroAuthorizationExtractor<Auth, UserOrInternal>,
    parent_id: Option<&str>,
) -> Result<(), ProjectError>
where
    Svc: EntityAccessService,
{
    if user.authorization.caller == UserOrInternalCaller::Internal {
        return Ok(());
    }
    let Some(parent_id) = parent_id else {
        return Ok(());
    };

    let user = &user.authorization.user;
    let _receipt = state
        .access_service
        .generate_entity_access_receipt::<EditAccessLevel>(
            &user.macro_user_id,
            user.user_context.organization_id.map(i64::from),
            parent_id,
            EntityType::Project,
        )
        .await
        .map_err(|_| ProjectError::Unauthorized)?;
    Ok(())
}

/// Mark a project tree as uploaded. This handler is mounted only on the internal router.
#[tracing::instrument(
    skip(state, user, request),
    fields(user_id = %user.authorization.user.macro_user_id),
    err
)]
pub async fn mark_uploaded_handler<T, Svc, Auth>(
    State(state): State<ProjectRouterState<T, Svc, Auth>>,
    user: MacroAuthorizationExtractor<Auth, UserOrInternal>,
    Json(request): Json<MarkProjectUploadedRequest>,
) -> Result<Json<MarkProjectUploadedResponse>, ProjectError>
where
    T: ProjectService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let project_ids = state
        .service
        .mark_projects_uploaded(&ProjectId::from(&*request.project_id))
        .await?;
    Ok(Json(MarkProjectUploadedResponse { project_ids }))
}
