//! Handlers for `POST /documents` and the internal `POST /internal/documents`.

use crate::axum_router::DocumentRejection;
use documents_core::adapters::DocumentAdapters;
use std::str::FromStr;

use axum::{Json, extract::State};
use entity_access_core::ports::EntityAccessService;
use entity_access_inbound::axum_extractors::ProjectBodyAccessLevelExtractorV2;
use entity_registry_inbound::CreationPrincipalExtractor;
use model_owner::CreationPrincipal;
use permissions_types::share_permission::access_level::EditAccessLevel;
use shared_types::document::response::CreateDocumentRequest;
use shared_types::document::{FileType, FileTypeExt};
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::UserOrInternal, macro_authorization_inbound::UserOrInternalCaller,
};

use super::DocumentRouterState;
use documents_core::models::{
    DocumentError, ImportEmailAttachmentRepoArgs, InitialLinkShare, NewDocument,
};
use documents_core::ports::DocumentService;
use documents_core::response::CreateDocumentResponse;

/// Handler for `POST /documents`.
///
/// Creates a new document, generates an S3 presigned upload URL, and returns
/// the document metadata with the URL for the client to upload to.
#[utoipa::path(
    tag = "document",
    post,
    path = "/documents",
    operation_id = "create_document",
    request_body = CreateDocumentRequest,
    responses(
        (status = 200, body = inline(CreateDocumentResponse)),
        (status = 400, body = model_error_response::ErrorResponse),
        (status = 401, body = model_error_response::ErrorResponse),
        (status = 409, body = model_error_response::ErrorResponse),
        (status = 422, description = "Document name exceeds the maximum length", body = model_error_response::ErrorResponse),
        (status = 500, body = model_error_response::ErrorResponse),
    )
)]
#[tracing::instrument(skip(state, project))]
pub async fn create_document_handler<
    T: DocumentService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    Adapters: DocumentAdapters,
>(
    State(state): State<DocumentRouterState<T, Svc, Auth, Adapters>>,
    CreationPrincipalExtractor { principal, .. }: CreationPrincipalExtractor<Auth>,
    project: ProjectBodyAccessLevelExtractorV2<EditAccessLevel, CreateDocumentRequest, Svc, Auth>,
) -> Result<Json<CreateDocumentResponse>, DocumentRejection<DocumentError>> {
    let result: Result<_, DocumentError> = async move {
        let req = project.into_inner();

        if req.email_attachment_id.is_some() {
            return Err(DocumentError::Unauthorized);
        }

        let job_id = req.job_id.clone();
        let response_data = state
            .service
            .create_document(&principal, new_document(req), job_id)
            .await?;

        Ok(Json(CreateDocumentResponse {
            error: false,
            data: response_data,
        }))
    }
    .await;
    result.map_err(DocumentRejection)
}

/// Handler for the internal `POST /internal/documents`.
///
/// Creates a document owned by the calling or acting user. Only an internal
/// caller may import an email attachment.
#[tracing::instrument(skip(state, caller, project), fields(user_id=?caller.authorization.user.macro_user_id))]
pub async fn create_document_internal_handler<
    T: DocumentService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    Adapters: DocumentAdapters,
>(
    State(state): State<DocumentRouterState<T, Svc, Auth, Adapters>>,
    caller: MacroAuthorizationExtractor<Auth, UserOrInternal>,
    project: ProjectBodyAccessLevelExtractorV2<EditAccessLevel, CreateDocumentRequest, Svc, Auth>,
) -> Result<Json<CreateDocumentResponse>, DocumentRejection<DocumentError>> {
    let result: Result<_, DocumentError> = async {
        let req = project.into_inner();
        let is_internal = caller.authorization.caller == UserOrInternalCaller::Internal;
        let user = caller.authorization.user.macro_user_id;

        let response_data = match req.email_attachment_id {
            Some(email_attachment_id) if is_internal => {
                state
                    .service
                    .import_email_attachment(ImportEmailAttachmentRepoArgs {
                        email_attachment_id,
                        owner: user,
                        document: new_document(req),
                    })
                    .await?
            }
            Some(_) => return Err(DocumentError::Unauthorized),
            None => {
                let job_id = req.job_id.clone();
                state
                    .service
                    .create_document(&CreationPrincipal::User(user), new_document(req), job_id)
                    .await?
            }
        };

        Ok(Json(CreateDocumentResponse {
            error: false,
            data: response_data,
        }))
    }
    .await;
    result.map_err(DocumentRejection)
}

fn new_document(req: CreateDocumentRequest) -> NewDocument {
    let user_provided_file_type: Option<FileType> = req
        .file_type
        .as_deref()
        .and_then(|f| FileType::from_str(f).ok());

    let (document_name, file_type) = match user_provided_file_type {
        Some(file_type) => {
            let document_name = FileType::clean_document_name(&req.document_name);
            (document_name.unwrap_or(req.document_name), Some(file_type))
        }
        None => match FileType::split_suffix_match(req.document_name.as_str()) {
            Some((file_name, extension)) => {
                let file_type: Option<FileType> = FileType::from_str(extension).ok();
                (file_name.to_string(), file_type)
            }
            None => (req.document_name, None),
        },
    };

    // Log if the user-provided mime type does not match the file type
    if let (Some(ft), Some(user_mime_type)) = (file_type, &req.mime_type)
        && *user_mime_type != ft.mime_type()
    {
        tracing::warn!(
            file_type=?ft,
            mime_type=?user_mime_type,
            "provided mime type does not match file type"
        );
    }

    NewDocument {
        id: req.id,
        sha: req.sha,
        document_name,
        file_type,
        project_id: req.project_id,
        team_id: req.team_id,
        share_with_team: false,
        created_at: req.created_at,
        updated_at: None,
        sub_type: req
            .is_task
            .then_some(document_sub_type::DocumentSubType::Task),
        skip_history: req.skip_history,
        initial_link_share: InitialLinkShare::EntityDefault,
    }
}
