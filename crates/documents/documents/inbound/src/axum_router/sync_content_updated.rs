//! Handler for sync-content notifications from the synchronization service.

use super::DocumentRejection;
use activity_core::Actor;
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use document_id::DocumentId;
use documents_core::adapters::DocumentAdapters;
use entity_access_core::ports::EntityAccessService;
use macro_user_id::user_id::MacroUserIdStr;
use serde::Deserialize;
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::InternalOnly,
    macro_authorization_inbound::MacroAuthorizationExtractor,
};

use super::{DocumentRouterState, Params};
use documents_core::{
    events::DocumentSyncEditor, models::DocumentError, ports::DocumentContentEventService,
};

/// Attribution from the sync service's verified document token.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SyncContentUpdatedRequest {
    /// Legacy single agent actor from older Sync releases.
    pub actor: Option<String>,
    /// User represented by the legacy actor, if any.
    pub on_behalf_of: Option<String>,
    /// Editors accumulated by Sync since its last snapshot notification.
    #[serde(default)]
    pub editors: Vec<DocumentSyncEditor>,
}

/// Publish an event using the document's stored metadata.
#[tracing::instrument(err, skip(state, _internal_authorization))]
pub async fn sync_content_updated_handler<
    T: DocumentContentEventService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    Adapters: DocumentAdapters,
>(
    State(state): State<DocumentRouterState<T, Svc, Auth, Adapters>>,
    _internal_authorization: MacroAuthorizationExtractor<Auth, InternalOnly>,
    Path(Params { document_id }): Path<Params>,
    Json(request): Json<SyncContentUpdatedRequest>,
) -> Result<StatusCode, DocumentRejection<DocumentError>> {
    let result: Result<_, DocumentError> = async move {
        let mut editors = request.editors;
        // Sync releases before batched editors sent a single agent actor. Invalid
        // legacy ids are dropped, as they always were, so search still extracts.
        if let Some(actor) = request.actor.and_then(|actor| Actor::try_from(actor).ok()) {
            editors.push(DocumentSyncEditor {
                agent_correlation_id: None,
                actor,
                on_behalf_of: request
                    .on_behalf_of
                    .and_then(|user| MacroUserIdStr::try_from(user).ok()),
            });
        }
        state
            .service
            .publish_sync_content_updated(
                &DocumentId::parse(&document_id)
                    .map_err(|_| DocumentError::NotFound(document_id.clone()))?,
                editors,
            )
            .await?;
        Ok(StatusCode::OK)
    }
    .await;
    result.map_err(DocumentRejection)
}
