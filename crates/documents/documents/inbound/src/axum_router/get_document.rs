//! Handler for `GET /documents/{document_id}`.

use super::DocumentRejection;
use axum::{
    Json,
    extract::{Path, State},
};
use documents_core::adapters::DocumentAdapters;
use entity_access_core::ports::EntityAccessService;
use entity_access_inbound::axum_extractors::DocumentAccessExtractor;
use macro_authorization_core::ports::MacroAuthorizationService;
use permissions_types::share_permission::access_level::ViewAccessLevel;

use super::{DocumentRouterState, Params};
use documents_core::models::DocumentError;
use documents_core::ports::DocumentService;
use shared_types::response::TypedSuccessResponse;

use documents_core::response::{GetDocumentResponse, GetDocumentResponseData};

/// Handler for `GET /documents/{document_id}`.
///
/// Returns document metadata, user access level, and view location.
#[utoipa::path(
    tag = "document",
    get,
    path = "/documents/{document_id}",
    operation_id = "get_document",
    params(
        ("document_id" = String, Path, description = "Document ID")
    ),
    responses(
        (status = 200, body = TypedSuccessResponse<GetDocumentResponseData>),
        (status = 401, body = model_error_response::ErrorResponse),
        (status = 404, body = model_error_response::ErrorResponse),
        (status = 500, body = model_error_response::ErrorResponse),
    )
)]
#[tracing::instrument(skip(state, access), err)]
pub async fn get_document_handler<
    T: DocumentService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    Adapters: DocumentAdapters,
>(
    State(state): State<DocumentRouterState<T, Svc, Auth, Adapters>>,
    access: DocumentAccessExtractor<ViewAccessLevel, Svc, Auth>,
    Path(Params { document_id }): Path<Params>,
) -> Result<Json<GetDocumentResponse>, DocumentRejection<DocumentError>> {
    let result: Result<_, DocumentError> = async move {
        let response_data = state
            .service
            .get_document(access.entity_access_receipt)
            .await?;

        Ok(Json(GetDocumentResponse {
            error: false,
            data: response_data,
        }))
    }
    .await;
    result.map_err(DocumentRejection)
}
