//! Handler for `PUT /documents/{document_id}/snapshot`.

use axum::{
    body::Bytes,
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
};
use documents_core::adapters::DocumentAdapters;
use entity_access_core::ports::EntityAccessService;
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::InternalOnly,
    macro_authorization_inbound::MacroAuthorizationExtractor,
};

use super::{DocumentRouterState, Params};
use documents_core::models::DocumentError;
use documents_core::ports::DocumentService;

/// Accepts raw snapshot bytes and stores them in S3.
///
/// Served outside `ensure_document_exists`: only internal callers reach the
/// existence check, so it can't be used to probe ids.
#[tracing::instrument(skip(state, body, _internal_authorization))]
pub async fn put_snapshot_handler<
    T: DocumentService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    Adapters: DocumentAdapters,
>(
    State(state): State<DocumentRouterState<T, Svc, Auth, Adapters>>,
    _internal_authorization: MacroAuthorizationExtractor<Auth, InternalOnly>,
    Path(Params { document_id }): Path<Params>,
    body: Bytes,
) -> impl IntoResponse {
    // Look the document up only once the caller is known to be internal.
    match state
        .service
        .internal_get_basic_document(&document_id)
        .await
    {
        Ok(_) => {}
        Err(DocumentError::NotFound(_)) => return StatusCode::NOT_FOUND.into_response(),
        Err(e) => {
            tracing::error!(error=?e, document_id=document_id, "unable to check if document exists");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    }
    match state
        .service
        .upload_snapshot(&document_id, body.to_vec())
        .await
    {
        Ok(()) => StatusCode::OK.into_response(),
        Err(e) => {
            tracing::error!(error=?e, document_id=document_id, "failed to upload snapshot");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}
