//! Document presentation updates use the same checked edit receipt as metadata edits.

use crate::axum_router::DocumentRejection;
use axum::{Json, extract::State};
use documents_core::adapters::DocumentAdapters;
use entity_kind::EntityAppearance;
use macro_authorization_core::ports::MacroAuthorizationService;
use permissions_types::share_permission::access_level::EditAccessLevel;
use {
    entity_access_core::ports::EntityAccessService,
    entity_access_inbound::axum_extractors::DocumentAccessExtractor,
};

use super::DocumentRouterState;
use documents_core::{models::DocumentError, ports::DocumentService};

/// Replace a document's presentation overrides without editing its content.
#[utoipa::path(
    put,
    path = "/documents/{document_id}/appearance",
    tag = "document",
    params(("document_id" = String, Path, description = "Document ID")),
    operation_id = "set_document_appearance",
    request_body = EntityAppearance,
    responses((status = 200, body = EntityAppearance), (status = 400), (status = 403), (status = 404))
)]
#[tracing::instrument(err, skip(state, access))]
pub async fn set_appearance<
    T: DocumentService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    Adapters: DocumentAdapters,
>(
    access: DocumentAccessExtractor<EditAccessLevel, Svc, Auth>,
    State(state): State<DocumentRouterState<T, Svc, Auth, Adapters>>,
    Json(appearance): Json<EntityAppearance>,
) -> Result<Json<EntityAppearance>, DocumentRejection<DocumentError>> {
    let result: Result<_, DocumentError> = async {
        state
            .service
            .set_appearance(access.entity_access_receipt, appearance)
            .await
            .map(Json)
    }
    .await;
    result.map_err(DocumentRejection)
}
