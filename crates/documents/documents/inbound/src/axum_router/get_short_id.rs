//! Handler for `GET /documents/{document_id}/short_id`.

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

/// Short ID response.
#[derive(serde::Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ShortIdResponse {
    /// The short id of the document.
    short_id: String,
}

/// Handler for `GET /documents/{document_id}/short_id`.
///
/// Returns the short UUID for a document.
#[utoipa::path(
    tag = "document",
    get,
    path = "/documents/{document_id}/short_id",
    operation_id = "get_document_short_id",
    params(
        ("document_id" = String, Path, description = "Document ID")
    ),
    responses(
        (status = 200, body = String),
        (status = 401, body = model_error_response::ErrorResponse),
        (status = 404, body = model_error_response::ErrorResponse),
        (status = 500, body = model_error_response::ErrorResponse),
    )
)]
#[tracing::instrument(skip(state, access), err)]
pub async fn get_short_id_handler<
    T: DocumentService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    Adapters: DocumentAdapters,
>(
    State(state): State<DocumentRouterState<T, Svc, Auth, Adapters>>,
    access: DocumentAccessExtractor<ViewAccessLevel, Svc, Auth>,
    Path(Params { document_id }): Path<Params>,
) -> Result<Json<ShortIdResponse>, DocumentRejection<DocumentError>> {
    let result: Result<_, DocumentError> = async move {
        let short_id = state
            .service
            .get_short_id(access.entity_access_receipt)
            .await?;

        Ok(Json(ShortIdResponse { short_id }))
    }
    .await;
    result.map_err(DocumentRejection)
}
