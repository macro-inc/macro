//! Handler for `PUT /documents/{document_id}/interaction`.

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
};
use documents_core::adapters::DocumentAdapters;
use entity_access_core::ports::EntityAccessService;
use serde::Deserialize;
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::InternalOnly,
    macro_authorization_inbound::MacroAuthorizationExtractor,
};

use super::{DocumentRouterState, Params};
use documents_core::events::InteractionReason;
use documents_core::ports::DocumentService;

/// Request body for an interaction report from sync-service.
#[derive(Deserialize)]
pub struct InteractionRequest {
    reason: InteractionReason,
}

/// Records a document interaction event.
#[tracing::instrument(skip(state, body, _internal_authorization))]
pub async fn put_interaction_handler<
    T: DocumentService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    Adapters: DocumentAdapters,
>(
    State(state): State<DocumentRouterState<T, Svc, Auth, Adapters>>,
    _internal_authorization: MacroAuthorizationExtractor<Auth, InternalOnly>,
    Path(Params { document_id }): Path<Params>,
    Json(body): Json<InteractionRequest>,
) -> impl IntoResponse {
    match state
        .service
        .record_interaction(&document_id, body.reason)
        .await
    {
        Ok(()) => StatusCode::OK.into_response(),
        Err(e) => {
            tracing::error!(error=?e, document_id=document_id, "failed to record interaction");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}
