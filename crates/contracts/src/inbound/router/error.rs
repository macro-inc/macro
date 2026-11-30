//! How refusals and failures read over HTTP.

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::domain::models::{FieldId, PacketError};
use crate::domain::ports::ContractsError;

/// Why a request was refused, for a client to branch on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = ContractsErrorCode)]
pub enum ErrorCode {
    /// Only a draft can be changed this way.
    NotDraft,
    /// Only a packet out for signature can be changed this way.
    NotInFlight,
    /// The packet is not ready to send.
    CannotSend,
    /// These two packets cannot be merged.
    CannotMerge,
    /// The packet needs a database.
    NoDatabase,
    /// The recipient cannot act on the packet now.
    NotYourTurn,
    /// The signer has not agreed to sign electronically.
    DisclosureRequired,
    /// The change would leave a signer with nowhere to sign.
    SignatureFieldLost,
    /// The signature or initials are blank.
    SignatureMissing,
    /// The signature or initials image is too large.
    SignatureTooLarge,
    /// A field is not on the packet.
    FieldsMisplaced,
    /// Required fields are still empty; `fieldIds` lists them.
    FieldsIncomplete,
    /// The recipient is not on the packet.
    UnknownRecipient,
    /// The input breaks a limit; `message` says which.
    Invalid,
    /// Nothing by that id exists for the caller.
    NotFound,
    /// The signing link is not available.
    LinkUnavailable,
    /// The file is not a PDF.
    NotPdf,
    /// The file is too large.
    TooLarge,
    /// Too many requests.
    RateLimited,
    /// The server failed.
    Internal,
}

/// The body of every refusal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ContractsErrorResponse)]
pub struct ErrorResponse {
    /// Why, for a client to branch on.
    pub code: ErrorCode,
    /// Why, in words.
    pub message: String,
    /// The fields still to complete, when that is why.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub field_ids: Vec<FieldId>,
}

/// A service error on its way out as a response.
#[derive(Debug)]
pub struct ApiError(pub ContractsError);

impl From<ContractsError> for ApiError {
    fn from(error: ContractsError) -> Self {
        Self(error)
    }
}

impl ApiError {
    fn status_and_code(&self) -> (StatusCode, ErrorCode) {
        match &self.0 {
            ContractsError::Packet(error) => match error {
                PacketError::NotDraft => (StatusCode::CONFLICT, ErrorCode::NotDraft),
                PacketError::NotInFlight => (StatusCode::CONFLICT, ErrorCode::NotInFlight),
                PacketError::CannotSend => (StatusCode::CONFLICT, ErrorCode::CannotSend),
                PacketError::CannotMerge => (StatusCode::CONFLICT, ErrorCode::CannotMerge),
                PacketError::NotYourTurn => (StatusCode::CONFLICT, ErrorCode::NotYourTurn),
                PacketError::DisclosureRequired => {
                    (StatusCode::CONFLICT, ErrorCode::DisclosureRequired)
                }
                PacketError::SignatureFieldLost => {
                    (StatusCode::CONFLICT, ErrorCode::SignatureFieldLost)
                }
                PacketError::NoDatabase => (StatusCode::BAD_REQUEST, ErrorCode::NoDatabase),
                PacketError::SignatureMissing => {
                    (StatusCode::BAD_REQUEST, ErrorCode::SignatureMissing)
                }
                PacketError::SignatureTooLarge => {
                    (StatusCode::PAYLOAD_TOO_LARGE, ErrorCode::SignatureTooLarge)
                }
                PacketError::FieldsMisplaced => {
                    (StatusCode::BAD_REQUEST, ErrorCode::FieldsMisplaced)
                }
                PacketError::FieldsIncomplete { .. } => {
                    (StatusCode::BAD_REQUEST, ErrorCode::FieldsIncomplete)
                }
                PacketError::UnknownRecipient => {
                    (StatusCode::BAD_REQUEST, ErrorCode::UnknownRecipient)
                }
                PacketError::Invalid(_) => (StatusCode::BAD_REQUEST, ErrorCode::Invalid),
            },
            ContractsError::NotFound => (StatusCode::NOT_FOUND, ErrorCode::NotFound),
            ContractsError::LinkUnavailable => (StatusCode::NOT_FOUND, ErrorCode::LinkUnavailable),
            ContractsError::NotPdf => (StatusCode::UNSUPPORTED_MEDIA_TYPE, ErrorCode::NotPdf),
            ContractsError::TooLarge => (StatusCode::PAYLOAD_TOO_LARGE, ErrorCode::TooLarge),
            ContractsError::RateLimited => (StatusCode::TOO_MANY_REQUESTS, ErrorCode::RateLimited),
            ContractsError::Internal(_) => (StatusCode::INTERNAL_SERVER_ERROR, ErrorCode::Internal),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, code) = self.status_and_code();
        let message = match &self.0 {
            // What failed inside is logged, never sent.
            ContractsError::Internal(report) => {
                tracing::error!(error = ?report, "contracts request failed");
                "internal server error".to_owned()
            }
            other => other.to_string(),
        };
        let field_ids = match self.0 {
            ContractsError::Packet(PacketError::FieldsIncomplete { field_ids }) => field_ids,
            _ => Vec::new(),
        };
        let body = ErrorResponse {
            code,
            message,
            field_ids,
        };
        (status, Json(body)).into_response()
    }
}
