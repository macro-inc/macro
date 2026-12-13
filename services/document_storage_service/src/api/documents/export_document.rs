use std::str::FromStr;

use crate::api::context::ApiContext;
use crate::api::context::{AuthorizationService, EntityAccessService};
use crate::service::cloudfront::{get_cloudfront_signed_options, get_presigned_url};
use axum::{
    Extension, Json,
    extract::{Path, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use entity_access_core::models::EntityAccessReceipt;
use entity_access_inbound::axum_extractors::DocumentAccessExtractor;
use model_owner::Owner;
use office_assets_core::OfficeAssetError;
use office_runtime_core::{OfficeRuntimeError, SyncedOfficeExport};
use s3_key::document_key_url_path;
use sha2::{Digest, Sha256};
use shared_types::{
    document::{DocumentBasic, FileType, response::LocationResponseData},
    response::{ErrorResponse, GenericErrorResponse},
};
use {documents_core::docx_export::DocxExport, documents_core::docx_export::export_docx};
use {
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::UserOrInternal,
};

use permissions_types::share_permission::access_level::ViewAccessLevel;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::location::get_presigned_url_by_type;

/// Bumped whenever the unified Office export serialization changes so older cached exports in
/// `temp_files/` are never served again.
const OFFICE_EXPORT_REVISION: u32 = 1;

#[allow(unused, reason = "this could probably be removed wait for tests")]
// The document_id field here is not used within the function handler body. Instead we use
// DocumentBasic::document_id which is the same thing (it comes from the same path) but it is
// handled in middleware
#[derive(Deserialize)]
pub struct Params {
    pub document_id: String,
}

#[derive(Deserialize, Serialize, ToSchema)]
pub struct ExportDocumentResponse {
    /// The presigned url to download the raw content of the document
    pub presigned_url: String,
}

/// Generates a presigned url to download the raw content of the document
/// For files with modification layers, they will not be applied in the downloaded file.
#[utoipa::path(
        tag = "document",
        get,
        path = "/documents/{document_id}/export",
        operation_id = "export_document",
        params(
            ("document_id" = String, Path, description = "Document ID")
        ),
        responses(
            (status = 200, body=ExportDocumentResponse),
            (status = 304, body=GenericErrorResponse),
            (status = 401, body=GenericErrorResponse),
            (status = 404, body=GenericErrorResponse),
            (status = 409, description = "DOCX upload is still processing, or its live export is waiting to be built; retry the export.", body=ErrorResponse),
            (status = 413, description = "The Word document is too large to export.", body=ErrorResponse),
            (status = 500, body=GenericErrorResponse),
        )
    )]
#[tracing::instrument(skip(state, user, access), fields(user_id=?user.authorization.user.macro_user_id))]
pub async fn handler(
    access: DocumentAccessExtractor<ViewAccessLevel, EntityAccessService, AuthorizationService>,
    Path(Params { .. }): Path<Params>,
    State(state): State<ApiContext>,
    user: MacroAuthorizationExtractor<AuthorizationService, UserOrInternal>,
    document_context: Extension<DocumentBasic>,
) -> Result<Response, Response> {
    tracing::info!("export document");
    if let Some(file_type) = document_context.file_type.as_deref() {
        let file_type = FileType::from_str(file_type).map_err(|e| {
            tracing::error!(error=?e, "unable to convert file type");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ErrorResponse {
                    message: "unable to convert file type".into(),
                }),
            )
                .into_response()
        })?;

        if matches!(
            file_type,
            FileType::Docx | FileType::Pptx | FileType::Xlsx | FileType::Xlsm
        ) {
            match try_export_unified_office(
                &state,
                &access.entity_access_receipt,
                &document_context.document_id,
            )
            .await
            {
                Ok(UnifiedOfficeExport::Ready(presigned_url)) => {
                    return Ok((
                        StatusCode::OK,
                        Json(ExportDocumentResponse { presigned_url }),
                    )
                        .into_response());
                }
                Ok(UnifiedOfficeExport::Fallthrough) => {}
                Err(UnifiedOfficeExportError::Busy) => {
                    return Ok((
                        StatusCode::CONFLICT,
                        [(header::RETRY_AFTER, "1")],
                        Json(ErrorResponse {
                            message: "Document is still processing. Please retry shortly.".into(),
                        }),
                    )
                        .into_response());
                }
                Err(UnifiedOfficeExportError::TooLarge) => {
                    return Ok((
                        StatusCode::PAYLOAD_TOO_LARGE,
                        Json(ErrorResponse {
                            message: "The document is too large to export.".into(),
                        }),
                    )
                        .into_response());
                }
                Err(UnifiedOfficeExportError::Internal(err)) => {
                    tracing::error!(error = ?err, "unable to export unified office document");
                    return Err((
                        StatusCode::INTERNAL_SERVER_ERROR,
                        Json(ErrorResponse {
                            message: "unable to export document".into(),
                        }),
                    )
                        .into_response());
                }
            }
        }

        let presigned_url = match file_type {
            FileType::Docx => match export_docx(&state, &state, access.entity_access_receipt).await
            {
                Ok(DocxExport::Ready(url)) => Ok(url),
                Ok(DocxExport::Processing) => {
                    return Ok((
                        StatusCode::CONFLICT,
                        [(axum::http::header::RETRY_AFTER, "1")],
                        Json(ErrorResponse {
                            message: "Document is still processing. Please retry shortly.".into(),
                        }),
                    )
                        .into_response());
                }
                Ok(DocxExport::TooLarge) => {
                    return Ok((
                        StatusCode::PAYLOAD_TOO_LARGE,
                        Json(ErrorResponse {
                            message: "The document is too large to export.".into(),
                        }),
                    )
                        .into_response());
                }
                Ok(DocxExport::Unavailable) => {
                    return Ok((
                        StatusCode::NOT_FOUND,
                        Json(ErrorResponse {
                            message: "The original file is no longer available.".into(),
                        }),
                    )
                        .into_response());
                }
                Err(error) => Err(anyhow::Error::new(error)),
            },
            _ => {
                export_basic_document(
                    &state,
                    &document_context.owner,
                    &document_context.document_id,
                    file_type,
                )
                .await
            }
        }
        .map_err(|e| {
            tracing::error!(error=?e, "unable to export document");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ErrorResponse {
                    message: "unable to export document".into(),
                }),
            )
                .into_response()
        })?;

        Ok((
            StatusCode::OK,
            Json(ExportDocumentResponse { presigned_url }),
        )
            .into_response())
    } else {
        // If there is no file type on the document, we can't export it
        tracing::warn!("attempted to export document with no file type");
        Ok((
            StatusCode::NOT_IMPLEMENTED,
            Json(ErrorResponse {
                message: "cannot export document with no file type".into(),
            }),
        )
            .into_response())
    }
}

enum UnifiedOfficeExport {
    Ready(String),
    Fallthrough,
}

enum UnifiedOfficeExportError {
    Busy,
    TooLarge,
    Internal(anyhow::Error),
}

/// Version-keyed temporary export cache key (`temp_files/{document_id}-office-{sha}.{ext}`).
///
/// Keeps the two-segment `temp_files/` shape so storage event consumers classify it as a
/// temporary export and S3 lifecycle rules expire it automatically.
pub(crate) fn office_export_cache_key(document_id: &str, version: &str, extension: &str) -> String {
    let mut hash = Sha256::new();
    hash.update((document_id.len() as u64).to_be_bytes());
    hash.update(document_id.as_bytes());
    hash.update((version.len() as u64).to_be_bytes());
    hash.update(version.as_bytes());
    hash.update((extension.len() as u64).to_be_bytes());
    hash.update(extension.as_bytes());
    hash.update(OFFICE_EXPORT_REVISION.to_be_bytes());
    format!(
        "temp_files/{document_id}-office-{:x}.{extension}",
        hash.finalize()
    )
}

fn sign_office_export_key(ctx: &ApiContext, key: &str) -> anyhow::Result<String> {
    let signed_options = get_cloudfront_signed_options(
        &ctx.config
            .document_storage_service_cloudfront_signer_public_key_id,
        ctx.config
            .document_storage_service_cloudfront_signer_private_key
            .as_ref(),
        ctx.config
            .document_storage_service_presigned_url_expiry_seconds,
    )?;
    get_presigned_url(
        &ctx.config
            .document_storage_service_cloudfront_distribution_url,
        &document_key_url_path(key),
        &signed_options,
    )
}

#[tracing::instrument(skip_all, fields(document_id = %document_id, cache_hit))]
async fn try_export_unified_office(
    ctx: &ApiContext,
    access: &EntityAccessReceipt<ViewAccessLevel>,
    document_id: &str,
) -> Result<UnifiedOfficeExport, UnifiedOfficeExportError> {
    // Fast-path: check version-keyed S3 cache via `sync.version()` before fetching the room
    // snapshot or prefetching binary assets. Legacy rooms (`docxMeta` / `pptxMeta`) never write
    // `-office-` keys, so they always miss here and fall through below.
    if let Some((_format, extension, version)) = ctx
        .office_runtime
        .room_version_if_synced(access)
        .await
        .map_err(map_office_export_error)?
    {
        let cache_key = office_export_cache_key(document_id, &version, extension);
        let exists = ctx
            .s3_client
            .exists(&cache_key)
            .await
            .map_err(UnifiedOfficeExportError::Internal)?;
        if exists {
            tracing::Span::current().record("cache_hit", true);
            let url = sign_office_export_key(ctx, &cache_key)
                .map_err(UnifiedOfficeExportError::Internal)?;
            return Ok(UnifiedOfficeExport::Ready(url));
        }
    }

    tracing::Span::current().record("cache_hit", false);
    match ctx
        .office_runtime
        .export_synced_office_file_if_unified(access)
        .await
        .map_err(map_office_export_error)?
    {
        SyncedOfficeExport::Exported(exported) => {
            let cache_version = exported
                .version
                .unwrap_or_else(|| opc_core::Sha256Hex::digest(&exported.bytes).to_string());
            let cache_key =
                office_export_cache_key(document_id, &cache_version, exported.extension);
            let exists = ctx
                .s3_client
                .exists(&cache_key)
                .await
                .map_err(UnifiedOfficeExportError::Internal)?;
            if !exists {
                ctx.s3_client
                    .upload_document_with_content_type(
                        &cache_key,
                        exported.bytes,
                        exported.content_type.as_str(),
                    )
                    .await
                    .map_err(UnifiedOfficeExportError::Internal)?;
            }
            let url = sign_office_export_key(ctx, &cache_key)
                .map_err(UnifiedOfficeExportError::Internal)?;
            Ok(UnifiedOfficeExport::Ready(url))
        }
        SyncedOfficeExport::NotSynced | SyncedOfficeExport::LegacySchema => {
            Ok(UnifiedOfficeExport::Fallthrough)
        }
    }
}

fn map_office_export_error(err: OfficeRuntimeError) -> UnifiedOfficeExportError {
    match err {
        OfficeRuntimeError::LegacyArchivePending | OfficeRuntimeError::ConflictBusy => {
            UnifiedOfficeExportError::Busy
        }
        OfficeRuntimeError::RoomStateTooLarge
        | OfficeRuntimeError::Asset(
            OfficeAssetError::TooLarge { .. } | OfficeAssetError::BatchBudgetExceeded { .. },
        ) => UnifiedOfficeExportError::TooLarge,
        other => UnifiedOfficeExportError::Internal(anyhow::Error::new(other)),
    }
}

/// Wrapper for get_presigned_url_by_type to export basic documents
async fn export_basic_document(
    ctx: &ApiContext,
    owner: &Owner,
    document_id: &str,
    file_type: FileType,
) -> anyhow::Result<String> {
    let result = get_presigned_url_by_type(
        ctx,
        owner,
        document_id,
        Some(file_type),
        None,  // document_version_id not needed for export
        false, // get_converted_docx_url not needed for basic export
    )
    .await?;
    match result {
        LocationResponseData::PresignedUrl(presigned_url) => Ok(presigned_url),
        LocationResponseData::PresignedUrls(_) => {
            anyhow::bail!("expected presigned url type only")
        }
    }
}
