use std::borrow::Cow;

use macro_rpc::error::{ErrorCodes, RpcError};
use tonic::Code;

/// The document storage internal RPC error reasons.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, strum::Display, strum::IntoStaticStr, strum::EnumString,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    /// The request contained an invalid field or unsupported filter.
    InvalidRequest,
    /// The entity exists under another owner.
    OwnedElsewhere,
    /// Another operation holds the vault lease.
    VaultBusy,
    /// A required vault provider or role is unavailable.
    VaultUnavailable,
    /// The caller's search lanes or allowance are saturated.
    SearchBusy,
    /// The operation failed.
    Internal,
}

/// Maps DSS error reasons to their gRPC status codes.
#[derive(Debug)]
pub struct DssErrors;

impl ErrorCodes for DssErrors {
    type Code = ErrorCode;

    const DOMAIN: &'static str = "document-storage.macro.com";

    fn grpc_code(code: ErrorCode) -> Code {
        match code {
            ErrorCode::InvalidRequest => Code::InvalidArgument,
            ErrorCode::OwnedElsewhere | ErrorCode::VaultBusy => Code::FailedPrecondition,
            ErrorCode::VaultUnavailable => Code::Unavailable,
            ErrorCode::SearchBusy => Code::ResourceExhausted,
            ErrorCode::Internal => Code::Internal,
        }
    }

    fn invalid_argument() -> ErrorCode {
        ErrorCode::InvalidRequest
    }
}

/// A DSS operation failure returned by server implementations.
#[derive(Debug, thiserror::Error)]
#[error("{code}: {message}")]
pub struct ErrorResponse {
    /// The reason reported to the client.
    pub code: ErrorCode,
    /// Sanitized detail for logs and caller errors.
    pub message: Cow<'static, str>,
}

impl ErrorResponse {
    /// Construct an error response with a static sanitized message.
    pub const fn new(code: ErrorCode, message: &'static str) -> Self {
        Self {
            code,
            message: Cow::Borrowed(message),
        }
    }

    /// Construct an error response with an owned sanitized message.
    pub fn owned(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: Cow::Owned(message.into()),
        }
    }
}

/// A DSS internal RPC failure.
pub type DssRpcError = RpcError<DssErrors>;
