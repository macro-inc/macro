//! Handler for `GET /documents/{document_id}/location_v3`.

use super::DocumentRejection;
use axum::{
    Extension, Json,
    extract::{Path, Query, State},
    http::HeaderMap,
};
use documents_core::adapters::DocumentAdapters;
use entity_access_core::ports::EntityAccessService;
use entity_access_inbound::axum_extractors::DocumentAccessExtractor;
use macro_authorization_core::ports::MacroAuthorizationService;
use permissions_types::share_permission::access_level::ViewAccessLevel;
use shared_types::document::DocumentBasic;

use super::{DocumentRouterState, Params};
use documents_core::content::DocumentContentState;
use documents_core::models::{DocumentError, LocationQueryParams};
use documents_core::ports::DocumentService;
use documents_core::response::LocationResponseV3;

/// Handler for `GET /documents/{document_id}/location_v3`.
///
/// Returns a presigned URL or sync service content for accessing the document.
#[utoipa::path(
    tag = "document",
    get,
    path = "/documents/{document_id}/location_v3",
    operation_id = "get_document_location_v3",
    params(
        ("document_id" = String, Path, description = "Document ID"),
        ("document_version_id" = Option<i64>, Query, description = "A specific document version id to get the location for."),
        ("get_converted_docx_url" = Option<bool>, Query, description = "If true, this will return the converted docx url.")
    ),
    responses(
        (status = 200, body = LocationResponseV3),
        (status = 401, body = model_error_response::ErrorResponse),
        (status = 404, body = model_error_response::ErrorResponse),
        (status = 410, body = model_error_response::ErrorResponse),
        (status = 500, body = model_error_response::ErrorResponse),
    )
)]
#[tracing::instrument(skip(state, access, document_context), err)]
pub async fn get_location_v3_handler<
    T: DocumentService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    Adapters: DocumentAdapters,
>(
    access: DocumentAccessExtractor<ViewAccessLevel, Svc, Auth>,
    State(state): State<DocumentRouterState<T, Svc, Auth, Adapters>>,
    Extension(document_context): Extension<DocumentBasic>,
    Path(Params { document_id }): Path<Params>,
    Query(params): Query<LocationQueryParams>,
) -> Result<(HeaderMap, Json<LocationResponseV3>), DocumentRejection<DocumentError>> {
    let result: Result<_, DocumentError> = async move {
        let response_data = state
            .service
            .get_document_location(&document_context, access.entity_access_receipt, params)
            .await?;

        let mut header_map = HeaderMap::new();
        header_map.append("content-type", "application/json".parse().unwrap());
        let cache_control = if response_data.content().state == DocumentContentState::Ready {
            "max-age=300"
        } else {
            "no-store"
        };
        header_map.append("Cache-Control", cache_control.parse().unwrap());

        Ok((header_map, Json(response_data)))
    }
    .await;
    result.map_err(DocumentRejection)
}
