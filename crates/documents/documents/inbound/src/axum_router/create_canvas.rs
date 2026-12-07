//! Handler for `POST /documents/create_canvas`.

use super::DocumentRejection;
use axum::{Json, extract::State};
use documents_core::adapters::DocumentAdapters;
use entity_access_core::ports::EntityAccessService;
use entity_access_inbound::axum_extractors::ProjectBodyAccessLevelExtractorV2;
use entity_registry_inbound::CreationPrincipalExtractor;
use macro_authorization_core::ports::MacroAuthorizationService;
use permissions_types::share_permission::access_level::{AccessLevel, EditAccessLevel};

use super::DocumentRouterState;
use documents_core::create::NewDocumentMetadata;
use documents_core::models::{
    CreateCanvasDocumentRequest, CreateCanvasDocumentResponse, DocumentError,
};
use documents_core::permission_token::encode_principal_permission_token;
use documents_core::ports::DocumentService;
use documents_core::ports::create::DocumentCreationService;

/// Creates and initializes a Canvas in one backend-owned lifecycle.
#[utoipa::path(
    tag = "document",
    post,
    path = "/documents/create_canvas",
    request_body = CreateCanvasDocumentRequest,
    responses(
        (status = 200, body = inline(CreateCanvasDocumentResponse)),
        (status = 400, body = model_error_response::ErrorResponse),
        (status = 401, body = model_error_response::ErrorResponse),
        (status = 409, body = model_error_response::ErrorResponse),
        (status = 500, body = model_error_response::ErrorResponse),
    )
)]
#[tracing::instrument(skip(state, project))]
pub async fn create_canvas_handler<
    T: DocumentService + DocumentCreationService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    Adapters: DocumentAdapters,
>(
    State(state): State<DocumentRouterState<T, Svc, Auth, Adapters>>,
    CreationPrincipalExtractor { principal, .. }: CreationPrincipalExtractor<Auth>,
    project: ProjectBodyAccessLevelExtractorV2<
        EditAccessLevel,
        CreateCanvasDocumentRequest,
        Svc,
        Auth,
    >,
) -> Result<Json<CreateCanvasDocumentResponse>, DocumentRejection<DocumentError>> {
    let result: Result<_, DocumentError> = async move {
        let req = project.into_inner();

        let mut metadata = NewDocumentMetadata::builder(req.document_name);
        if let Some(project_id) = req.project_id {
            metadata = metadata.project_id(project_id);
        }

        let created = state
            .creator
            .create_canvas(&principal, metadata.build())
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

        Ok(Json(CreateCanvasDocumentResponse {
            document_id,
            document_metadata,
            token,
        }))
    }
    .await;
    result.map_err(DocumentRejection)
}
