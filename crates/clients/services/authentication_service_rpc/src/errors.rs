//! The API's error codes, how each travels over gRPC, and the errors the
//! SDK's implementations fail with.

use macro_rpc::error::{ErrorCodes, RpcError};
use tonic::Code;

/// Why the authentication service refused or failed a call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::Display)]
pub enum ErrorCode {
    /// The grant behind a token is gone or lacks permissions: the user
    /// must authorize again.
    ReauthorizationRequired,
    /// The provider refused the grant (revoked, expired, or blocked by the
    /// user's organization), or the caller may not use it.
    Forbidden,
    /// No such link, grant or user.
    NotFound,
    /// The request conflicts with what exists, e.g. deleting an active
    /// user.
    Conflict,
    /// The request is malformed.
    InvalidRequest,
    /// The service or a provider behind it cannot answer now; retry later.
    Unavailable,
    /// The service failed.
    Internal,
}

/// The API's [`ErrorCodes`]: each [`ErrorCode`] as a gRPC code and an
/// `ErrorInfo` reason in the `authentication-service.macro.com` domain.
#[derive(Debug)]
pub struct AuthErrors;

impl ErrorCodes for AuthErrors {
    type Code = ErrorCode;

    const DOMAIN: &'static str = "authentication-service.macro.com";

    fn grpc_code(code: ErrorCode) -> Code {
        match code {
            ErrorCode::ReauthorizationRequired | ErrorCode::Conflict => Code::FailedPrecondition,
            ErrorCode::Forbidden => Code::PermissionDenied,
            ErrorCode::NotFound => Code::NotFound,
            ErrorCode::InvalidRequest => Code::InvalidArgument,
            ErrorCode::Unavailable => Code::Unavailable,
            ErrorCode::Internal => Code::Internal,
        }
    }

    fn reason(code: ErrorCode) -> &'static str {
        match code {
            ErrorCode::ReauthorizationRequired => "REAUTHORIZATION_REQUIRED",
            ErrorCode::Forbidden => "FORBIDDEN",
            ErrorCode::NotFound => "NOT_FOUND",
            ErrorCode::Conflict => "CONFLICT",
            ErrorCode::InvalidRequest => "INVALID_REQUEST",
            ErrorCode::Unavailable => "UNAVAILABLE",
            ErrorCode::Internal => "INTERNAL",
        }
    }

    fn from_reason(reason: &str) -> Option<ErrorCode> {
        Some(match reason {
            "REAUTHORIZATION_REQUIRED" => ErrorCode::ReauthorizationRequired,
            "FORBIDDEN" => ErrorCode::Forbidden,
            "NOT_FOUND" => ErrorCode::NotFound,
            "CONFLICT" => ErrorCode::Conflict,
            "INVALID_REQUEST" => ErrorCode::InvalidRequest,
            "UNAVAILABLE" => ErrorCode::Unavailable,
            "INTERNAL" => ErrorCode::Internal,
            _ => return None,
        })
    }

    fn invalid_argument() -> ErrorCode {
        ErrorCode::InvalidRequest
    }
}

/// What the service implementation answers: a code and a message for the
/// caller's logs.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{code}: {message}")]
pub struct ErrorResponse {
    /// Why.
    pub code: ErrorCode,
    /// Detail for logs; never a secret.
    pub message: String,
}

impl ErrorResponse {
    /// An error with `code` and `message`.
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

/// A gRPC call to the authentication service that failed.
pub type AuthRpcError = RpcError<AuthErrors>;

/// What a caller needs of any implementation's error: the service's
/// [`ErrorCode`], when it answered one.
pub trait CallError: std::error::Error + Send + Sync + 'static {
    /// The service's code, when it answered one.
    fn code(&self) -> Option<ErrorCode>;
}

impl CallError for ErrorResponse {
    fn code(&self) -> Option<ErrorCode> {
        Some(self.code)
    }
}

impl CallError for AuthRpcError {
    fn code(&self) -> Option<ErrorCode> {
        RpcError::code(self)
    }
}
