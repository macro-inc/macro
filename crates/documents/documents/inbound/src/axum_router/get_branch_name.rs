//! Handler for `GET /documents/{document_id}/branch_name`.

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
use document_sub_type::DocumentSubType;
use documents_core::models::DocumentError;
use documents_core::ports::DocumentService;

/// Branch name response.
#[derive(serde::Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct BranchNameResponse {
    /// The short id of the document.
    pub short_id: String,
    /// The git branch name for the task document.
    pub branch_name: String,
}

/// Handler for `GET /documents/{document_id}/branch_name`.
///
/// Returns the short UUID and git branch name for a task document.
/// Returns 400 if the document is not a task.
#[utoipa::path(
    tag = "document",
    get,
    path = "/documents/{document_id}/branch_name",
    operation_id = "get_document_branch_name",
    params(
        ("document_id" = String, Path, description = "Document ID")
    ),
    responses(
        (status = 200, body = BranchNameResponse),
        (status = 400, body = model_error_response::ErrorResponse),
        (status = 401, body = model_error_response::ErrorResponse),
        (status = 404, body = model_error_response::ErrorResponse),
        (status = 500, body = model_error_response::ErrorResponse),
    )
)]
#[tracing::instrument(skip(state, access), err)]
pub async fn get_branch_name_handler<
    T: DocumentService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    Adapters: DocumentAdapters,
>(
    State(state): State<DocumentRouterState<T, Svc, Auth, Adapters>>,
    access: DocumentAccessExtractor<ViewAccessLevel, Svc, Auth>,
    Path(Params { document_id }): Path<Params>,
) -> Result<Json<BranchNameResponse>, DocumentRejection<DocumentError>> {
    let result: Result<_, DocumentError> = async move {
        let receipt = access.entity_access_receipt;

        let document = state.service.get_document(receipt.clone()).await?;

        match document.document_metadata.metadata.sub_type {
            Some(DocumentSubType::Task) => {
                let task_branch_name = state
                    .service
                    .get_task_branch_name(
                        receipt,
                        document.document_metadata.metadata.document_name.clone(),
                    )
                    .await?;
                Ok(Json(BranchNameResponse {
                    short_id: task_branch_name.short_id,
                    branch_name: task_branch_name.branch_name,
                }))
            }
            Some(
                DocumentSubType::Snippet
                | DocumentSubType::Skill
                | DocumentSubType::InitiativeDescription,
            )
            | None => Err(DocumentError::BadRequest(format!(
                "document {document_id} is not a task"
            ))),
        }
    }
    .await;
    result.map_err(DocumentRejection)
}
