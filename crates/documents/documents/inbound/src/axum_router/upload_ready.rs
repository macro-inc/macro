//! Handler for `POST /internal/documents/{document_id}/upload-ready`.

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use documents_core::adapters::DocumentAdapters;
use entity_access_core::ports::EntityAccessService;
use serde::Serialize;
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::InternalOnly,
    macro_authorization_inbound::MacroAuthorizationExtractor,
};

use super::{DocumentRejection, DocumentRouterState, Params};
use documents_core::{
    models::DocumentError, ports::DocumentUploadReadyService, upload_finalize::UploadReadyOutcome,
};

/// What marking the document ready did.
#[derive(Debug, Serialize)]
pub struct UploadReadyResponse {
    /// The outcome; `not_uploaded` answers 409.
    pub outcome: UploadReadyOutcome,
}

/// Marks a document ready right after the calling service uploaded its bytes,
/// once object storage holds them.
#[tracing::instrument(err, skip(state, _internal_authorization))]
pub async fn upload_ready_handler<
    T: DocumentUploadReadyService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    Adapters: DocumentAdapters,
>(
    State(state): State<DocumentRouterState<T, Svc, Auth, Adapters>>,
    _internal_authorization: MacroAuthorizationExtractor<Auth, InternalOnly>,
    Path(Params { document_id }): Path<Params>,
) -> Result<(StatusCode, Json<UploadReadyResponse>), DocumentRejection<DocumentError>> {
    let outcome = state.service.mark_upload_ready(&document_id).await?;
    let status = match outcome {
        UploadReadyOutcome::NotUploaded => StatusCode::CONFLICT,
        UploadReadyOutcome::Ready
        | UploadReadyOutcome::AlreadyReady
        | UploadReadyOutcome::LeftToFinalizer => StatusCode::OK,
    };
    Ok((status, Json(UploadReadyResponse { outcome })))
}
