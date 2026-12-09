//! Handler for `POST /documents/create_markdown`.

use super::DocumentRejection;
use axum::{Json, extract::State};
use documents_core::adapters::DocumentAdapters;
use entity_access_core::ports::EntityAccessService;
use entity_access_inbound::axum_extractors::ProjectBodyAccessLevelExtractorV2;
use entity_registry_inbound::CreationPrincipalExtractor;
use macro_authorization_core::ports::MacroAuthorizationService;
use permissions_types::share_permission::access_level::{AccessLevel, EditAccessLevel};

use super::DocumentRouterState;
use documents_core::create::{MarkdownSubtype, NewDocumentMetadata, NewMarkdownTextDocument};
use documents_core::models::{
    CreateMarkdownDocumentRequest, CreateMarkdownDocumentResponse, DocumentError,
};
use documents_core::permission_token::encode_principal_permission_token;
use documents_core::ports::DocumentService;
use documents_core::ports::create::DocumentCreationService;

/// Creates and initializes a markdown document in one backend-owned lifecycle.
#[utoipa::path(
    tag = "document",
    post,
    path = "/documents/create_markdown",
    request_body = CreateMarkdownDocumentRequest,
    responses(
        (status = 200, body = inline(CreateMarkdownDocumentResponse)),
        (status = 400, body = model_error_response::ErrorResponse),
        (status = 401, body = model_error_response::ErrorResponse),
        (status = 409, body = model_error_response::ErrorResponse),
        (status = 500, body = model_error_response::ErrorResponse),
    )
)]
#[tracing::instrument(skip(state, project))]
pub async fn create_markdown_handler<
    T: DocumentService + DocumentCreationService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    Adapters: DocumentAdapters,
>(
    State(state): State<DocumentRouterState<T, Svc, Auth, Adapters>>,
    CreationPrincipalExtractor { principal, .. }: CreationPrincipalExtractor<Auth>,
    project: ProjectBodyAccessLevelExtractorV2<
        EditAccessLevel,
        CreateMarkdownDocumentRequest,
        Svc,
        Auth,
    >,
) -> Result<Json<CreateMarkdownDocumentResponse>, DocumentRejection<DocumentError>> {
    let result: Result<_, DocumentError> = async move {
        let req = project.into_inner();

        let mut metadata = NewDocumentMetadata::builder(req.document_name);
        if let Some(project_id) = req.project_id {
            metadata = metadata.project_id(project_id);
        }
        if req.skip_history {
            metadata = metadata.skip_history();
        }

        let created = state
            .creator
            .create_markdown_text(
                &principal,
                NewMarkdownTextDocument {
                    metadata: metadata.build(),
                    markdown: req.markdown.unwrap_or_default(),
                    subtype: MarkdownSubtype::Note,
                },
            )
            .await?;

        let document_id = created.document_id().to_string();
        let document_metadata = created
            .response()
            .document_response
            .document_metadata
            .metadata
            .clone();

        let token = encode_principal_permission_token(
            &principal,
            document_id.clone(),
            AccessLevel::Edit,
            &state.document_permission_jwt_secret,
        )
        .map_err(|e| {
            tracing::error!(error=?e, "failed to encode permission token");
            DocumentError::Internal(e.into())
        })?
        .into_inner();

        Ok(Json(CreateMarkdownDocumentResponse {
            document_id,
            document_metadata,
            token,
        }))
    }
    .await;
    result.map_err(DocumentRejection)
}
