use std::str::FromStr;

use crate::api::context::{AuthorizationService, EntityAccessService};
use crate::{
    api::{context::ApiContext, documents::utils},
    model::{
        request::documents::save::SaveDocumentRequest,
        response::documents::save::{SaveDocumentResponse, SaveDocumentResponseData},
    },
};
use axum::{
    Extension,
    extract::{Json, Path, State},
    http::StatusCode,
    response::IntoResponse,
};
use entity_access_inbound::axum_extractors::DocumentAccessExtractor;
use entity_access_inbound::axum_extractors::ProjectBodyAccessLevelExtractorV2;
use permissions_types::share_permission::access_level::EditAccessLevel;
use shared_types::document::response::DocumentResponseMetadata;
use shared_types::{
    document::{DocumentBasic, FileType, FileTypeExt},
    response::{ErrorResponse, GenericErrorResponse, GenericResponse},
};
use {
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::UserOrInternal,
};

use super::save::save_document;
use documents_hex::domain::ports::DocxLiveFlag;

#[derive(serde::Deserialize)]
pub struct Params {
    pub document_id: String,
}

/// Creates a new version of a document
#[utoipa::path(
        tag = "document",
        put,
        path = "/documents/{document_id}",
        params(
            ("document_id" = String, Path, description = "Document ID")
        ),
        request_body = SaveDocumentRequest,
        responses(
            (status = 200, body=SaveDocumentResponse),
            (status = 304, body=GenericErrorResponse),
            (status = 401, body=GenericErrorResponse),
            (status = 404, body=GenericErrorResponse),
            (status = 409, description = "New parts for a Word document edited in Macro: change it through the Word document tools.", body=GenericErrorResponse),
            (status = 500, body=GenericErrorResponse),
        )
    )]
#[tracing::instrument(skip(ctx, user, document_context, _access, project), fields(user_id=?user.authorization.user.macro_user_id))]
pub async fn save_document_handler(
    _access: DocumentAccessExtractor<EditAccessLevel, EntityAccessService, AuthorizationService>,
    State(ctx): State<ApiContext>,
    user: MacroAuthorizationExtractor<AuthorizationService, UserOrInternal>,
    document_context: Extension<DocumentBasic>,
    Path(Params { document_id }): Path<Params>,
    project: ProjectBodyAccessLevelExtractorV2<
        EditAccessLevel,
        SaveDocumentRequest,
        EntityAccessService,
        AuthorizationService,
    >,
) -> impl IntoResponse {
    let req = project.into_inner();

    if document_context.deleted_at.is_some() {
        return (
            StatusCode::BAD_REQUEST,
            Json(ErrorResponse {
                message: "cannot modify deleted document".into(),
            }),
        )
            .into_response();
    }

    if req.new_bom.is_some()
        && let Some(refused) = refuse_new_parts(&ctx, &document_id, &document_context).await
    {
        return refused;
    }

    // Ensure we have a valid file type
    let file_type: FileType = match document_context
        .file_type
        .as_deref()
        .and_then(|f| FileType::from_str(f).ok())
    {
        Some(file_type) => match file_type {
            // NOTE: docx files are now all converted to pdf
            FileType::Docx => FileType::Pdf,
            _ => file_type,
        },
        None => {
            tracing::error!("invalid file type");
            return GenericResponse::builder()
                .message("invalid file type")
                .is_error(true)
                .send(StatusCode::BAD_REQUEST);
        }
    };

    if file_type.is_image() {
        tracing::error!(file_type=?file_type, "cannot simple save image file");
        return GenericResponse::builder()
            .message("cannot simple save image file")
            .is_error(true)
            .send(StatusCode::BAD_REQUEST);
    }

    // Prevalidation for saving documents
    match file_type {
        FileType::Docx => unreachable!("docx files are now converted to pdf"),
        FileType::Pdf => {
            tracing::trace!("pre-validation for static file");
            if req.modification_data.is_none() {
                tracing::error!("requested to save file no modification data");
                return GenericResponse::builder()
                    .message("modificationData is required")
                    .is_error(true)
                    .send(StatusCode::BAD_REQUEST);
            }
        } // Static files require modification data to be present
        _ => {
            tracing::trace!("pre-validation for editable file");
            // The sha must be provided to save a standard editable file
            if req.sha.is_none() {
                tracing::error!("requested to save file no sha");
                return GenericResponse::builder()
                    .message("sha is required")
                    .is_error(true)
                    .send(StatusCode::BAD_REQUEST);
            }
        } // Standard editable files do not require modification data to be present but do require
          // a sha
    }

    let document_metadata: DocumentResponseMetadata = match save_document(
        &ctx.db,
        &ctx.redis_client,
        &ctx.s3_client,
        &document_id,
        file_type,
        &document_context,
        req,
    )
    .await
    {
        Ok(document_metadata) => document_metadata,
        Err((status_code, message, cleanup)) => {
            tracing::error!(error=%message, "unable to save document");
            if let Some((document_id, document_version_id)) = cleanup {
                utils::cleanup_document_version_on_error(
                    &ctx.db,
                    document_id.as_str(),
                    document_version_id,
                    file_type.as_str(),
                )
                .await;
            }
            return GenericResponse::builder()
                .message(message.as_str())
                .is_error(true)
                .send(status_code);
        }
    };

    GenericResponse::builder()
        .data(&SaveDocumentResponseData {
            document_metadata,
            presigned_url: None,
        })
        .send(StatusCode::OK)
}

/// A Word document opened in Macro lives in its room, which new parts would
/// never reach: they are refused (409) rather than dropped silently. `None`
/// when the parts may be saved.
pub(in crate::api) async fn refuse_new_parts(
    ctx: &ApiContext,
    document_id: &str,
    document: &DocumentBasic,
) -> Option<axum::response::Response> {
    if document.file_type.as_deref() != Some(FileType::Docx.as_str())
        || !ctx.docx_live.flag.enabled(&document.owner).await
    {
        return None;
    }
    match ctx.sync_service_client.exists(document_id).await {
        Ok(false) => None,
        Ok(true) => Some(
            GenericResponse::builder()
                .message(
                    "this Word document is edited in Macro; use the Word document tools to change it",
                )
                .is_error(true)
                .send(StatusCode::CONFLICT),
        ),
        Err(error) => {
            tracing::error!(error = ?error, "unable to check for the document's room");
            Some(
                GenericResponse::builder()
                    .message("unable to check whether the document is edited in Macro")
                    .is_error(true)
                    .send(StatusCode::INTERNAL_SERVER_ERROR),
            )
        }
    }
}
