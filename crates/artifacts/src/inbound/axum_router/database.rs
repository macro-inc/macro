//! `POST /artifacts/{document_id}/database/ops`: row changes to an
//! artifact's own database from someone who can use the artifact.
//!
//! The body and every answer are the database op batch's
//! (`POST /databases/{id}/ops`), so the frame sends a page's own-database
//! call here unchanged when its viewer has "Can use" and not Edit on the
//! database.

use std::time::Duration;

use databases::domain::models::OpBatch;
use databases::inbound::axum_router::ops::{ApplyOpsRequest, ApplyOpsResponse, OpRefusalResponse};
use models_permissions::share_permission::access_level::CommentAccessLevel;
use rate_limit::{RateLimitConfig, RateLimitKey, RateLimitService};

use super::*;

/// How many batches one viewer may send to one artifact's database in a
/// window. Writes follow a person's gestures, so this only stops a page
/// that loops.
const WRITES: RateLimitConfig = RateLimitConfig {
    max_count: 300,
    window: Duration::from_secs(5 * 60),
};

/// Apply a batch of row inserts, updates and deletes to the artifact's own
/// database, as the database's op batch does, for anyone who can use the
/// artifact ("Can use", stored as Comment). Any op that is not a row change
/// refuses the whole batch: tables, columns, options and views need edit
/// access to the database itself. Writes stop when the artifact is trashed.
#[utoipa::path(
    tag = "artifacts",
    post,
    path = "/artifacts/{document_id}/database/ops",
    operation_id = "apply_artifact_database_ops",
    params(("document_id" = String, Path, description = "The artifact document")),
    request_body = ApplyOpsRequest,
    responses(
        (status = 200, body = ApplyOpsResponse),
        (status = 400, description = "An op was refused; nothing was written", body = OpRefusalResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, description = "The caller cannot use the artifact", body = ErrorResponse),
        (status = 404, description = "No such artifact, it keeps no database, or it is trashed", body = ErrorResponse),
        (status = 409, description = "A table moved from its base version", body = ErrorResponse),
        (status = 429, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
pub async fn apply_database_ops_handler<T, D, Svc, Auth, L>(
    State(state): State<ArtifactsRouterState<T, D, Svc, Auth, L>>,
    access: DocumentAccessExtractor<CommentAccessLevel, Svc, Auth>,
    Json(request): Json<ApplyOpsRequest>,
) -> Result<Json<ApplyOpsResponse>, ArtifactError>
where
    T: ArtifactsApi,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    L: RateLimitService + Clone,
{
    let receipt = access.entity_access_receipt;
    let viewer = receipt
        .acting_user_id()
        .map(|user_id| user_id.as_ref().to_owned());
    spend(
        &state.limiter,
        RateLimitKey::builder(&"artifact-database-writes")
            .append(&receipt.entity().entity_id)
            .append(&viewer)
            .finish(),
        WRITES,
    )
    .await?;

    let applied = state
        .service
        .apply_database_rows(
            &receipt,
            OpBatch {
                ops: request.ops,
                base_versions: request.base_versions,
            },
        )
        .await?;
    Ok(Json(ApplyOpsResponse {
        results: applied.results,
        changes: applied.changes,
    }))
}
