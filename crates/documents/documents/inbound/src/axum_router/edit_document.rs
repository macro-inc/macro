//! Handler for `PATCH /documents/{document_id}`.

use super::DocumentRejection;
use axum::{
    Extension, Json,
    extract::{Path, State},
};
use documents_core::adapters::DocumentAdapters;
use entity_access_core::ports::EntityAccessService;
use macro_authorization_core::ports::MacroAuthorizationService;
use permissions_types::share_permission::access_level::EditAccessLevel;
use shared_types::document::DocumentBasic;
use shared_types::response::GenericSuccessResponse;
use {
    entity_access_inbound::axum_extractors::DocumentAccessExtractor,
    entity_access_inbound::axum_extractors::ProjectBodyAccessLevelExtractorV2,
};

use super::{DocumentRouterState, Params};
use documents_core::models::{DocumentError, EditDocumentServiceArgs};
use documents_core::ports::DocumentService;

/// Edit document response.
#[derive(serde::Serialize, utoipa::ToSchema)]
pub struct EditDocumentResponse {
    /// Whether an error occurred.
    pub error: bool,
    /// The response data.
    pub data: GenericSuccessResponse,
}

/// Handler for `PATCH /documents/{document_id}`.
///
/// Edits document metadata such as name or project, and modifies
/// the document's share permissions. Requires edit access to the document,
/// and edit access to the target project if moving the document.
#[utoipa::path(
    tag = "document",
    patch,
    path = "/documents/{document_id}",
    operation_id = "edit_document",
    params(
        ("document_id" = String, Path, description = "Document ID")
    ),
    request_body = EditDocumentServiceArgs,
    responses(
        (status = 200, body = EditDocumentResponse),
        (status = 400, body = model_error_response::ErrorResponse),
        (status = 401, body = model_error_response::ErrorResponse),
        (status = 404, body = model_error_response::ErrorResponse),
        (status = 500, body = model_error_response::ErrorResponse),
    )
)]
#[tracing::instrument(skip(state, access, doc, project), err)]
pub async fn edit_document_handler<
    T: DocumentService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    Adapters: DocumentAdapters,
>(
    access: DocumentAccessExtractor<EditAccessLevel, Svc, Auth>,
    State(state): State<DocumentRouterState<T, Svc, Auth, Adapters>>,
    doc: Extension<DocumentBasic>,
    Path(Params { document_id }): Path<Params>,
    project: ProjectBodyAccessLevelExtractorV2<EditAccessLevel, EditDocumentServiceArgs, Svc, Auth>,
) -> Result<Json<EditDocumentResponse>, DocumentRejection<DocumentError>> {
    let result: Result<_, DocumentError> = async move {
        if doc.deleted_at.is_some() {
            return Err(DocumentError::BadRequest(
                "cannot modify deleted document".to_string(),
            ));
        }

        let args = project.into_inner();
        // A scoped session shares nothing; this route's path can't say whether
        // its body does.
        agent_attribution::context::refuse_sharing(args.share_permission.is_some())
            .map_err(|refused| DocumentError::Forbidden(refused.to_string()))?;

        state
            .service
            .edit_document(access.entity_access_receipt, doc.0, args)
            .await?;

        Ok(Json(EditDocumentResponse {
            error: false,
            data: GenericSuccessResponse::default(),
        }))
    }
    .await;
    result.map_err(DocumentRejection)
}
