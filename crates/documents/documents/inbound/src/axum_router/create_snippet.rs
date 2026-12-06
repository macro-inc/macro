//! Handler for `POST /documents/create_snippet`.

use super::DocumentRejection;
use axum::{Json, extract::State};
use documents_core::adapters::DocumentAdapters;
use entity_access_core::ports::EntityAccessService;
use entity_access_inbound::axum_extractors::ProjectBodyAccessLevelExtractorV2;
use entity_registry_inbound::CreationPrincipalExtractor;
use macro_authorization_core::ports::MacroAuthorizationService;
use permissions_types::share_permission::access_level::EditAccessLevel;

use super::DocumentRouterState;
use documents_core::create::{MarkdownSubtype, NewDocumentMetadata, NewMarkdownTextDocument};
use documents_core::models::{CreateSnippetRequest, CreateSnippetResponse, DocumentError};
use documents_core::ports::DocumentService;
use documents_core::ports::create::DocumentCreationService;

/// Creates a snippet document with initialized markdown content in one
/// backend-owned lifecycle. Snippets are created personal; team sharing is
/// toggled separately via `PUT /documents/{document_id}/team_share`.
#[utoipa::path(
    tag = "document",
    post,
    path = "/documents/create_snippet",
    request_body = CreateSnippetRequest,
    responses(
        (status = 200, body = inline(CreateSnippetResponse)),
        (status = 400, body = model_error_response::ErrorResponse),
        (status = 401, body = model_error_response::ErrorResponse),
        (status = 500, body = model_error_response::ErrorResponse),
    )
)]
#[tracing::instrument(skip(state, project))]
pub async fn create_snippet_handler<
    T: DocumentService + DocumentCreationService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    Adapters: DocumentAdapters,
>(
    State(state): State<DocumentRouterState<T, Svc, Auth, Adapters>>,
    CreationPrincipalExtractor { principal, .. }: CreationPrincipalExtractor<Auth>,
    project: ProjectBodyAccessLevelExtractorV2<EditAccessLevel, CreateSnippetRequest, Svc, Auth>,
) -> Result<Json<CreateSnippetResponse>, DocumentRejection<DocumentError>> {
    let result: Result<_, DocumentError> = async move {
        let req = project.into_inner();

        let mut metadata = NewDocumentMetadata::builder(req.snippet_name);
        if let Some(project_id) = req.project_id {
            metadata = metadata.project_id(project_id);
        }

        let created = state
            .creator
            .create_markdown_text(
                &principal,
                NewMarkdownTextDocument {
                    metadata: metadata.build(),
                    markdown: req.markdown.unwrap_or_default(),
                    subtype: MarkdownSubtype::Snippet,
                },
            )
            .await?;

        Ok(Json(CreateSnippetResponse {
            document_id: created.document_id().to_string(),
        }))
    }
    .await;
    result.map_err(DocumentRejection)
}
