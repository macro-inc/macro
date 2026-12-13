//! HTTP status mapping for [`OfficeRuntimeError`] without leaking internal backend errors.

use axum::Json;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use model_error_response::ErrorResponse;
use office_assets_core::OfficeAssetError;
use office_runtime_core::OfficeRuntimeError;
use opc_core::OpcError;
use slides_core::SlidesError;
use word_core::WordError;

/// Thin transport wrapper turning [`OfficeRuntimeError`] into a consistent HTTP response.
#[derive(Debug)]
pub struct OfficeRuntimeRejection(pub OfficeRuntimeError);

impl From<OfficeRuntimeError> for OfficeRuntimeRejection {
    fn from(err: OfficeRuntimeError) -> Self {
        Self(err)
    }
}

impl IntoResponse for OfficeRuntimeRejection {
    fn into_response(self) -> Response {
        let err = self.0;
        let kind = err.kind_str();

        match err {
            OfficeRuntimeError::Unauthorized => (
                StatusCode::FORBIDDEN,
                Json(ErrorResponse {
                    message: "unauthorized document access".into(),
                }),
            )
                .into_response(),
            OfficeRuntimeError::NotFound
            | OfficeRuntimeError::LegacyArchiveMissing
            | OfficeRuntimeError::Asset(OfficeAssetError::NotFound(_)) => (
                StatusCode::NOT_FOUND,
                Json(ErrorResponse {
                    message: "office resource not found".into(),
                }),
            )
                .into_response(),
            OfficeRuntimeError::UnsupportedFileType
            | OfficeRuntimeError::Word(
                WordError::NotWordDocument { .. }
                | WordError::Opc(OpcError::Zip(_) | OpcError::MissingPart(_)),
            )
            | OfficeRuntimeError::Slides(
                SlidesError::NotPresentation { .. }
                | SlidesError::Opc(OpcError::Zip(_) | OpcError::MissingPart(_)),
            )
            | OfficeRuntimeError::Asset(OfficeAssetError::Opc(
                OpcError::Zip(_) | OpcError::MissingPart(_),
            )) => (
                StatusCode::BAD_REQUEST,
                Json(ErrorResponse {
                    message: "unsupported office file type".into(),
                }),
            )
                .into_response(),
            OfficeRuntimeError::InvalidAsset(reason)
            | OfficeRuntimeError::InvalidRequest(reason) => (
                StatusCode::BAD_REQUEST,
                Json(ErrorResponse {
                    message: reason.into(),
                }),
            )
                .into_response(),
            OfficeRuntimeError::Asset(
                OfficeAssetError::InvalidBlobRef(_)
                | OfficeAssetError::InvalidDocumentScope(_)
                | OfficeAssetError::EmptyPayload,
            ) => (
                StatusCode::BAD_REQUEST,
                Json(ErrorResponse {
                    message: "invalid office asset request".into(),
                }),
            )
                .into_response(),
            OfficeRuntimeError::LegacyRoomSchema => (
                StatusCode::CONFLICT,
                Json(ErrorResponse {
                    message: "office document room uses a legacy schema and cannot be opened in the unified runtime".into(),
                }),
            )
                .into_response(),
            OfficeRuntimeError::LegacyArchivePending | OfficeRuntimeError::ConflictBusy => (
                StatusCode::CONFLICT,
                [(header::RETRY_AFTER, "1")],
                Json(ErrorResponse {
                    message: "office document is busy or still processing; retry shortly".into(),
                }),
            )
                .into_response(),
            OfficeRuntimeError::LegacyArchiveFailed(_) => (
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(ErrorResponse {
                    message: "office document preparation permanently failed".into(),
                }),
            )
                .into_response(),
            OfficeRuntimeError::RoomStateTooLarge
            | OfficeRuntimeError::Asset(
                OfficeAssetError::TooLarge { .. } | OfficeAssetError::BatchBudgetExceeded { .. },
            ) => (
                StatusCode::PAYLOAD_TOO_LARGE,
                Json(ErrorResponse {
                    message: "office payload exceeds maximum supported size".into(),
                }),
            )
                .into_response(),
            OfficeRuntimeError::InvalidRoomState(_)
            | OfficeRuntimeError::Asset(_)
            | OfficeRuntimeError::Word(_)
            | OfficeRuntimeError::Slides(_)
            | OfficeRuntimeError::Sheets(_)
            | OfficeRuntimeError::Backend(_) => {
                tracing::error!(error_kind = kind, error = %err, "office runtime request failed");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(ErrorResponse {
                        message: "internal office runtime error".into(),
                    }),
                )
                    .into_response()
            }
        }
    }
}

#[cfg(test)]
mod test;
