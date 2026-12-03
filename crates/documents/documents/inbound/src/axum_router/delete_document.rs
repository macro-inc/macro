//! Handler for `DELETE /documents/{document_id}`.

use super::DocumentRejection;
use axum::{
    Extension, Json,
    extract::{Path, State},
};
use documents_core::adapters::DocumentAdapters;
use entity_access_core::ports::EntityAccessService;
use entity_access_inbound::axum_extractors::DocumentAccessExtractor;
use macro_authorization_core::ports::MacroAuthorizationService;
use permissions_types::share_permission::access_level::OwnerAccessLevel;
use shared_types::document::DocumentBasic;
use shared_types::response::GenericSuccessResponse;

use super::{DocumentRouterState, Params};
use documents_core::models::DocumentError;
use documents_core::ports::DocumentService;

/// Handler for `DELETE /documents/{document_id}`.
///
/// Soft-deletes a document (only owners can delete).
#[utoipa::path(
    tag = "document",
    delete,
    path = "/documents/{document_id}",
    operation_id = "delete_document",
    params(
        ("document_id" = String, Path, description = "Document ID")
    ),
    responses(
        (status = 200, body = GenericSuccessResponse),
        (status = 401, body = model_error_response::ErrorResponse),
        (status = 404, body = model_error_response::ErrorResponse),
        (status = 500, body = model_error_response::ErrorResponse),
    )
)]
#[tracing::instrument(skip(state, access, doc), err)]
pub async fn delete_document_handler<
    T: DocumentService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    Adapters: DocumentAdapters,
>(
    access: DocumentAccessExtractor<OwnerAccessLevel, Svc, Auth>,
    State(state): State<DocumentRouterState<T, Svc, Auth, Adapters>>,
    doc: Extension<DocumentBasic>,
    Path(Params { document_id }): Path<Params>,
) -> Result<Json<GenericSuccessResponse>, DocumentRejection<DocumentError>> {
    let result: Result<_, DocumentError> = async move {
        tracing::info!("delete document");

        state
            .service
            .delete_document(access.entity_access_receipt, doc.project_id.clone())
            .await?;

        Ok(Json(GenericSuccessResponse { success: true }))
    }
    .await;
    result.map_err(DocumentRejection)
}
