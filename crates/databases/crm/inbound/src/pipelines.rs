//! Thin HTTP adapters for pipeline creation, navigation, sharing and lifecycle.

use axum::{
    Json, Router,
    extract::{FromRef, Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use crm_core::pipelines::requirements::StageRequirement;
use crm_core::{
    auth::CrmTeamReceipt,
    pipelines::{
        AccessiblePipeline, CreatePipeline, PipelineError, PipelineService, PipelineSharing,
        records::{MAX_RECORD_PREVIEWS, PipelineRecord},
    },
};
use permissions_types::share_permission::{SharePermissionV2, UpdateSharePermissionRequestV2};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use uuid::Uuid;
use {
    entity_access_core::models::EditAccessLevel, entity_access_core::models::EntityAccessReceipt,
    entity_access_core::models::EntityType, entity_access_core::models::MemberTeamRole,
    entity_access_core::models::OwnerAccessLevel, entity_access_core::models::RequiredPermission,
    entity_access_core::models::ViewAccessLevel, entity_access_core::ports::EntityAccessService,
    entity_access_inbound::axum_extractors::MacroUserTeamExtractorV2,
};
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::MacroAuthorizationState,
    macro_authorization_inbound::UserOrInternal,
};

/// Services used by pipeline routes.
pub struct PipelineRouterState<P, E, A> {
    /// Pipeline domain service.
    pub service: Arc<P>,
    /// Entity access receipt issuer.
    pub access: Arc<E>,
    /// Authentication state.
    pub authorization: MacroAuthorizationState<A>,
}

impl<P, E, A> Clone for PipelineRouterState<P, E, A> {
    fn clone(&self) -> Self {
        Self {
            service: self.service.clone(),
            access: self.access.clone(),
            authorization: self.authorization.clone(),
        }
    }
}
impl<P, E, A> FromRef<PipelineRouterState<P, E, A>> for Arc<E> {
    fn from_ref(state: &PipelineRouterState<P, E, A>) -> Self {
        state.access.clone()
    }
}
impl<P, E, A> FromRef<PipelineRouterState<P, E, A>> for MacroAuthorizationState<A> {
    fn from_ref(state: &PipelineRouterState<P, E, A>) -> Self {
        state.authorization.clone()
    }
}

/// Mount at `/crm/pipelines`.
pub fn router<P, E, A, S>(state: PipelineRouterState<P, E, A>) -> Router<S>
where
    P: PipelineService,
    E: EntityAccessService,
    A: MacroAuthorizationService,
    S: Send + Sync + 'static,
{
    Router::new()
        .route("/", get(list::<P, E, A>).post(create::<P, E, A>))
        .route("/trash", get(trashed::<P, E, A>))
        .route("/{id}", get(read::<P, E, A>))
        .route("/{id}/table", get(table::<P, E, A>))
        .route(
            "/{id}/views/{view}/positions",
            get(view_positions::<P, E, A>),
        )
        .route(
            "/{id}/rows",
            get(rows::<P, E, A>).post(query_rows::<P, E, A>),
        )
        .route("/{id}/ops", post(apply_ops::<P, E, A>))
        .route("/{id}/previews", post(record_previews::<P, E, A>))
        .route(
            "/{id}/stage-requirements",
            get(stage_requirements::<P, E, A>).put(set_stage_requirement::<P, E, A>),
        )
        .route("/{id}/name", put(rename::<P, E, A>))
        .route("/{id}/sharing", put(share::<P, E, A>))
        .route(
            "/{id}/permissions",
            get(permissions::<P, E, A>).patch(update_permissions::<P, E, A>),
        )
        .route("/{id}/trash", put(trash::<P, E, A>))
        .with_state(state)
}

/// Create a private or team-shared pipeline.
#[utoipa::path(post, path = "/crm/pipelines", operation_id = "create_crm_pipeline", request_body = CreatePipeline,
    responses((status = 200, body = AccessiblePipeline)))]
pub async fn create<P: PipelineService, E: EntityAccessService, A: MacroAuthorizationService>(
    team: MacroUserTeamExtractorV2<MemberTeamRole, E, A>,
    State(state): State<PipelineRouterState<P, E, A>>,
    Json(input): Json<CreatePipeline>,
) -> Result<Json<AccessiblePipeline>, PipelineHttpError> {
    Ok(Json(
        state
            .service
            .create(
                CrmTeamReceipt::from_team_receipt(team.entity_access_receipt)?,
                input,
            )
            .await?,
    ))
}

/// List the caller's live pipelines in their CRM.
#[utoipa::path(get, path = "/crm/pipelines", operation_id = "list_crm_pipelines",
    responses((status = 200, body = Vec<AccessiblePipeline>)))]
pub async fn list<P: PipelineService, E: EntityAccessService, A: MacroAuthorizationService>(
    team: MacroUserTeamExtractorV2<MemberTeamRole, E, A>,
    State(state): State<PipelineRouterState<P, E, A>>,
) -> Result<Json<Vec<AccessiblePipeline>>, PipelineHttpError> {
    Ok(Json(
        state
            .service
            .list(CrmTeamReceipt::from_team_receipt(
                team.entity_access_receipt,
            )?)
            .await?,
    ))
}

/// List the caller's own trashed pipelines in their CRM, which only they can
/// restore, most recently trashed first, at most 100.
#[utoipa::path(get, path = "/crm/pipelines/trash", operation_id = "list_trashed_crm_pipelines",
    responses((status = 200, body = Vec<AccessiblePipeline>)))]
pub async fn trashed<P: PipelineService, E: EntityAccessService, A: MacroAuthorizationService>(
    team: MacroUserTeamExtractorV2<MemberTeamRole, E, A>,
    State(state): State<PipelineRouterState<P, E, A>>,
) -> Result<Json<Vec<AccessiblePipeline>>, PipelineHttpError> {
    Ok(Json(
        state
            .service
            .trashed(CrmTeamReceipt::from_team_receipt(
                team.entity_access_receipt,
            )?)
            .await?,
    ))
}

async fn receipt<T: RequiredPermission, E: EntityAccessService, A: MacroAuthorizationService>(
    access: &E,
    auth: MacroAuthorizationExtractor<A, UserOrInternal>,
    id: Uuid,
) -> Result<EntityAccessReceipt<T>, PipelineError> {
    Ok(access
        .generate_entity_access_receipt::<T>(
            &auth.authorization.user.macro_user_id,
            None,
            &id.to_string(),
            EntityType::CrmPipeline,
        )
        .await?)
}

/// Read one pipeline by its entity identity.
#[utoipa::path(get, path = "/crm/pipelines/{id}", operation_id = "get_crm_pipeline",
    params(("id" = Uuid, Path)), responses((status = 200, body = AccessiblePipeline)))]
pub async fn read<P: PipelineService, E: EntityAccessService, A: MacroAuthorizationService>(
    auth: MacroAuthorizationExtractor<A, UserOrInternal>,
    State(state): State<PipelineRouterState<P, E, A>>,
    Path(id): Path<Uuid>,
) -> Result<Json<AccessiblePipeline>, PipelineHttpError> {
    Ok(Json(
        state
            .service
            .get(receipt::<ViewAccessLevel, _, _>(&*state.access, auth, id).await?)
            .await?,
    ))
}

/// Read the host-owned table schema.
#[utoipa::path(get, path = "/crm/pipelines/{id}/table", operation_id = "get_crm_pipeline_table",
    params(("id" = Uuid, Path)), responses((status = 200, body = databases_core::models::TableDetail)))]
pub async fn table<P: PipelineService, E: EntityAccessService, A: MacroAuthorizationService>(
    auth: MacroAuthorizationExtractor<A, UserOrInternal>,
    State(state): State<PipelineRouterState<P, E, A>>,
    Path(id): Path<Uuid>,
) -> Result<Json<databases_core::models::TableDetail>, PipelineHttpError> {
    Ok(Json(
        state
            .service
            .table(receipt::<ViewAccessLevel, _, _>(&*state.access, auth, id).await?)
            .await?,
    ))
}

/// Read saved board positions through pipeline access.
#[utoipa::path(get, path = "/crm/pipelines/{id}/views/{view}/positions", operation_id = "get_crm_pipeline_view_positions",
    params(("id" = Uuid, Path), ("view" = Uuid, Path)), responses((status = 200, body = Vec<databases_core::models::CardPosition>)))]
pub async fn view_positions<
    P: PipelineService,
    E: EntityAccessService,
    A: MacroAuthorizationService,
>(
    auth: MacroAuthorizationExtractor<A, UserOrInternal>,
    State(state): State<PipelineRouterState<P, E, A>>,
    Path((id, view)): Path<(Uuid, Uuid)>,
) -> Result<Json<Vec<databases_core::models::CardPosition>>, PipelineHttpError> {
    Ok(Json(
        state
            .service
            .view_positions(
                receipt::<ViewAccessLevel, _, _>(&*state.access, auth, id).await?,
                databases_types::ViewId::from_uuid(view),
            )
            .await?,
    ))
}

/// Pagination through pipeline records.
#[derive(Deserialize, utoipa::IntoParams)]
pub struct RowsQuery {
    /// Continue after this row identity.
    pub after: Option<Uuid>,
}

/// Read pipeline records through pipeline access.
#[utoipa::path(get, path = "/crm/pipelines/{id}/rows", operation_id = "get_crm_pipeline_rows",
    params(("id" = Uuid, Path), RowsQuery), responses((status = 200, body = databases_core::storage::StorageRows)))]
pub async fn rows<P: PipelineService, E: EntityAccessService, A: MacroAuthorizationService>(
    auth: MacroAuthorizationExtractor<A, UserOrInternal>,
    State(state): State<PipelineRouterState<P, E, A>>,
    Path(id): Path<Uuid>,
    Query(query): Query<RowsQuery>,
) -> Result<Json<databases_core::storage::StorageRows>, PipelineHttpError> {
    Ok(Json(
        state
            .service
            .rows(
                receipt::<ViewAccessLevel, _, _>(&*state.access, auth, id).await?,
                query.after.map(databases_types::RowId::from_uuid),
            )
            .await?,
    ))
}

/// Query rows through pipeline access using the shared view protocol.
#[utoipa::path(post, path = "/crm/pipelines/{id}/rows", operation_id = "query_crm_pipeline_rows",
    request_body = databases_core::storage::StorageRowsQuery, params(("id" = Uuid, Path)), responses((status = 200, body = databases_core::storage::StorageRows)))]
pub async fn query_rows<
    P: PipelineService,
    E: EntityAccessService,
    A: MacroAuthorizationService,
>(
    auth: MacroAuthorizationExtractor<A, UserOrInternal>,
    State(state): State<PipelineRouterState<P, E, A>>,
    Path(id): Path<Uuid>,
    Json(query): Json<databases_core::storage::StorageRowsQuery>,
) -> Result<Json<databases_core::storage::StorageRows>, PipelineHttpError> {
    Ok(Json(
        state
            .service
            .query_rows(
                receipt::<ViewAccessLevel, _, _>(&*state.access, auth, id).await?,
                query,
            )
            .await?,
    ))
}

/// The companies or contacts whose names a pipeline's rows need.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PipelineRecordPreviewsRequest {
    /// Record ids, at most 100.
    pub record_ids: Vec<Uuid>,
}

/// The requested records this pipeline's rows reference that its viewer may see.
#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct PipelineRecordPreviews {
    /// Named records, in no particular order; any other requested id is left out.
    pub records: Vec<PipelineRecord>,
}

/// Name the companies or contacts a pipeline's rows reference.
///
/// For anyone who can view the pipeline: a team member without CRM access
/// sees which record each row is, though the records still don't open for
/// them. A record the pipeline doesn't reference, or that the viewer's team
/// membership wouldn't show, is left out.
#[utoipa::path(post, path = "/crm/pipelines/{id}/previews", operation_id = "preview_crm_pipeline_records",
    request_body = PipelineRecordPreviewsRequest, params(("id" = Uuid, Path)),
    responses((status = 200, body = PipelineRecordPreviews), (status = 400, description = "More than 100 ids")))]
pub async fn record_previews<
    P: PipelineService,
    E: EntityAccessService,
    A: MacroAuthorizationService,
>(
    auth: MacroAuthorizationExtractor<A, UserOrInternal>,
    State(state): State<PipelineRouterState<P, E, A>>,
    Path(id): Path<Uuid>,
    Json(request): Json<PipelineRecordPreviewsRequest>,
) -> Result<Json<PipelineRecordPreviews>, PipelineHttpError> {
    if request.record_ids.len() > MAX_RECORD_PREVIEWS {
        return Err(PipelineError::Invalid("Preview at most 100 records at a time").into());
    }
    Ok(Json(PipelineRecordPreviews {
        records: state
            .service
            .record_previews(
                receipt::<ViewAccessLevel, _, _>(&*state.access, auth, id).await?,
                &request.record_ids,
            )
            .await?,
    }))
}

/// Edit pipeline schema or records with the common typed operations.
#[utoipa::path(post, path = "/crm/pipelines/{id}/ops", operation_id = "apply_crm_pipeline_ops",
    request_body = databases_core::models::OpBatch, params(("id" = Uuid, Path)), responses((status = 200, body = databases_core::models::AppliedOps)))]
pub async fn apply_ops<P: PipelineService, E: EntityAccessService, A: MacroAuthorizationService>(
    auth: MacroAuthorizationExtractor<A, UserOrInternal>,
    State(state): State<PipelineRouterState<P, E, A>>,
    Path(id): Path<Uuid>,
    Json(batch): Json<databases_core::models::OpBatch>,
) -> Result<Json<databases_core::models::AppliedOps>, PipelineHttpError> {
    Ok(Json(
        state
            .service
            .apply_ops(
                receipt::<EditAccessLevel, _, _>(&*state.access, auth, id).await?,
                None,
                batch,
            )
            .await?,
    ))
}

/// Read requirements by stable stage and field identities.
#[utoipa::path(get, path = "/crm/pipelines/{id}/stage-requirements", operation_id = "get_crm_pipeline_stage_requirements",
    params(("id" = Uuid, Path)), responses((status = 200, body = Vec<StageRequirement>)))]
pub async fn stage_requirements<
    P: PipelineService,
    E: EntityAccessService,
    A: MacroAuthorizationService,
>(
    auth: MacroAuthorizationExtractor<A, UserOrInternal>,
    State(state): State<PipelineRouterState<P, E, A>>,
    Path(id): Path<Uuid>,
) -> Result<Json<Vec<StageRequirement>>, PipelineHttpError> {
    Ok(Json(
        state
            .service
            .stage_requirements(receipt::<ViewAccessLevel, _, _>(&*state.access, auth, id).await?)
            .await?,
    ))
}

/// Replace the required fields for one stage. An empty list removes its rule.
#[utoipa::path(put, path = "/crm/pipelines/{id}/stage-requirements", operation_id = "set_crm_pipeline_stage_requirement", request_body = StageRequirement,
    params(("id" = Uuid, Path)), responses((status = 204)))]
pub async fn set_stage_requirement<
    P: PipelineService,
    E: EntityAccessService,
    A: MacroAuthorizationService,
>(
    auth: MacroAuthorizationExtractor<A, UserOrInternal>,
    State(state): State<PipelineRouterState<P, E, A>>,
    Path(id): Path<Uuid>,
    Json(rule): Json<StageRequirement>,
) -> Result<StatusCode, PipelineHttpError> {
    state
        .service
        .set_stage_requirement(
            receipt::<EditAccessLevel, _, _>(&*state.access, auth, id).await?,
            rule,
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Rename input.
#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RenamePipeline {
    /// New display name.
    pub name: String,
}
/// Sharing input.
#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SharePipeline {
    /// Desired team grant.
    pub sharing: PipelineSharing,
}
/// Trash/restore input.
#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct TrashPipeline {
    /// True to trash; false to restore.
    pub trashed: bool,
}

/// Rename a pipeline.
#[utoipa::path(put, path = "/crm/pipelines/{id}/name", operation_id = "rename_crm_pipeline", request_body = RenamePipeline,
    params(("id" = Uuid, Path)), responses((status = 204)))]
pub async fn rename<P: PipelineService, E: EntityAccessService, A: MacroAuthorizationService>(
    auth: MacroAuthorizationExtractor<A, UserOrInternal>,
    State(state): State<PipelineRouterState<P, E, A>>,
    Path(id): Path<Uuid>,
    Json(input): Json<RenamePipeline>,
) -> Result<StatusCode, PipelineHttpError> {
    state
        .service
        .rename(
            receipt::<EditAccessLevel, _, _>(&*state.access, auth, id).await?,
            input.name,
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
/// Update sharing.
#[utoipa::path(put, path = "/crm/pipelines/{id}/sharing", operation_id = "share_crm_pipeline", request_body = SharePipeline,
    params(("id" = Uuid, Path)), responses((status = 204)))]
pub async fn share<P: PipelineService, E: EntityAccessService, A: MacroAuthorizationService>(
    auth: MacroAuthorizationExtractor<A, UserOrInternal>,
    State(state): State<PipelineRouterState<P, E, A>>,
    Path(id): Path<Uuid>,
    Json(input): Json<SharePipeline>,
) -> Result<StatusCode, PipelineHttpError> {
    state
        .service
        .share(
            receipt::<OwnerAccessLevel, _, _>(&*state.access, auth, id).await?,
            input.sharing,
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
/// Read the owner, team grant and channel recipients of a pipeline the caller can edit.
#[utoipa::path(get, path = "/crm/pipelines/{id}/permissions", operation_id = "get_crm_pipeline_permissions",
    params(("id" = Uuid, Path)), responses((status = 200, body = SharePermissionV2)))]
pub async fn permissions<
    P: PipelineService,
    E: EntityAccessService,
    A: MacroAuthorizationService,
>(
    auth: MacroAuthorizationExtractor<A, UserOrInternal>,
    State(state): State<PipelineRouterState<P, E, A>>,
    Path(id): Path<Uuid>,
) -> Result<Json<SharePermissionV2>, PipelineHttpError> {
    Ok(Json(
        state
            .service
            .share_permissions(receipt::<EditAccessLevel, _, _>(&*state.access, auth, id).await?)
            .await?,
    ))
}
/// Share a pipeline the caller can edit with channels, or change or remove
/// their access. Team access changes through `/sharing`; there is no share link.
#[utoipa::path(patch, path = "/crm/pipelines/{id}/permissions", operation_id = "update_crm_pipeline_permissions",
    request_body = UpdateSharePermissionRequestV2, params(("id" = Uuid, Path)),
    responses((status = 200, body = SharePermissionV2)))]
pub async fn update_permissions<
    P: PipelineService,
    E: EntityAccessService,
    A: MacroAuthorizationService,
>(
    auth: MacroAuthorizationExtractor<A, UserOrInternal>,
    State(state): State<PipelineRouterState<P, E, A>>,
    Path(id): Path<Uuid>,
    Json(request): Json<UpdateSharePermissionRequestV2>,
) -> Result<Json<SharePermissionV2>, PipelineHttpError> {
    Ok(Json(
        state
            .service
            .update_share_permissions(
                receipt::<EditAccessLevel, _, _>(&*state.access, auth, id).await?,
                request,
            )
            .await?,
    ))
}
/// Trash or restore a pipeline.
#[utoipa::path(put, path = "/crm/pipelines/{id}/trash", operation_id = "trash_crm_pipeline", request_body = TrashPipeline,
    params(("id" = Uuid, Path)), responses((status = 204)))]
pub async fn trash<P: PipelineService, E: EntityAccessService, A: MacroAuthorizationService>(
    auth: MacroAuthorizationExtractor<A, UserOrInternal>,
    State(state): State<PipelineRouterState<P, E, A>>,
    Path(id): Path<Uuid>,
    Json(input): Json<TrashPipeline>,
) -> Result<StatusCode, PipelineHttpError> {
    state
        .service
        .set_trashed(
            receipt::<OwnerAccessLevel, _, _>(&*state.access, auth, id).await?,
            input.trashed,
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// HTTP response mapping for the owning CRM domain error.
#[derive(Debug, thiserror::Error)]
#[error(transparent)]
pub struct PipelineHttpError(#[from] PipelineError);

impl From<crm_core::model::CrmError> for PipelineHttpError {
    fn from(error: crm_core::model::CrmError) -> Self {
        Self(PipelineError::from(error))
    }
}

impl IntoResponse for PipelineHttpError {
    fn into_response(self) -> Response {
        match self.0 {
            PipelineError::Invalid(message) => (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({"message": message})),
            )
                .into_response(),
            PipelineError::NotFound => StatusCode::NOT_FOUND.into_response(),
            PipelineError::Access(error) => {
                entity_access_inbound::axum_extractors::ExtractorError::from(error).into_response()
            }
            PipelineError::Crm(error) => {
                crate::axum_router::CrmHttpError::from(error).into_response()
            }
            PipelineError::Database(error) => {
                use databases_core::models::DatabaseError;
                let status = match error {
                    DatabaseError::InvalidOp(refusal) => {
                        return (
                            StatusCode::BAD_REQUEST,
                            Json(serde_json::json!({
                                "message": refusal.reason,
                                "op": refusal.op,
                                "row": refusal.row,
                                "column": refusal.column,
                                "taken": refusal.taken,
                            })),
                        )
                            .into_response();
                    }
                    DatabaseError::NotFound => StatusCode::NOT_FOUND,
                    DatabaseError::Unauthorized => StatusCode::FORBIDDEN,
                    DatabaseError::InvalidSchemaOperation(_)
                    | DatabaseError::InvalidSharing(_)
                    | DatabaseError::InvalidAppearance(_) => StatusCode::BAD_REQUEST,
                    DatabaseError::RowInUse
                    | DatabaseError::OptionInUse
                    | DatabaseError::VersionConflict => StatusCode::CONFLICT,
                    DatabaseError::Repo(error) => {
                        tracing::error!(error = ?error, "pipeline database request failed");
                        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
                    }
                };
                (
                    status,
                    Json(serde_json::json!({"message": error.to_string()})),
                )
                    .into_response()
            }
            error => {
                tracing::error!(error = ?error, "pipeline request failed");
                StatusCode::INTERNAL_SERVER_ERROR.into_response()
            }
        }
    }
}
