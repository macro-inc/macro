use macro_rpc::error::{ErrorCodes, RpcError};
use tonic::Code;

/// The cleanup service's error reasons.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, strum::Display, strum::IntoStaticStr, strum::EnumString,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    /// The request contained an invalid field.
    InvalidRequest,
    /// The entity exists under another owner.
    OwnedElsewhere,
    /// Another operation holds the vault lease.
    VaultBusy,
    /// A required vault provider or role is unavailable.
    VaultUnavailable,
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
            ErrorCode::Internal => Code::Internal,
        }
    }

    fn invalid_argument() -> ErrorCode {
        ErrorCode::InvalidRequest
    }
}

/// A DSS operation failure.
#[derive(Debug, thiserror::Error)]
#[error("{code}: {message}")]
pub struct ErrorResponse {
    /// The reason reported to the client.
    pub code: ErrorCode,
    /// Sanitized detail for logs.
    pub message: &'static str,
}

/// A cleanup RPC failure.
pub type DssRpcError = RpcError<DssErrors>;
