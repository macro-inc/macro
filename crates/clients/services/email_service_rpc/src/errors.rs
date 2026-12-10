//! The API's error codes, how each travels over gRPC, and the errors the
//! SDK's implementations fail with.

use macro_rpc::error::{ErrorCodes, RpcError};
use tonic::Code;

/// Why the email service refused or failed a call. Its string form is its
/// `ErrorInfo` reason.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    strum::Display,
    strum::IntoStaticStr,
    strum::EnumString,
    strum::EnumIter,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    /// The request is malformed, or a command is unconfirmed.
    InvalidRequest,
    /// No such message, mailbox or thread.
    NotFound,
    /// The subject may not do it: not an agent teammate, or the feature is
    /// off for the person.
    Forbidden,
    /// Well formed but not allowed now: a mailbox still seated, a send
    /// already going out, a thread with nothing to reply to.
    Refused,
    /// A cap or a usage limit is reached.
    LimitReached,
    /// The mail provider or the model behind the service failed or refused.
    Upstream,
    /// The service or a provider behind it cannot answer now; retry later.
    Unavailable,
    /// The service failed.
    Internal,
}

/// The API's [`ErrorCodes`]: each [`ErrorCode`] as a gRPC code, its
/// `ErrorInfo` reason in the `email-service.macro.com` domain.
#[derive(Debug)]
pub struct EmailErrors;

impl ErrorCodes for EmailErrors {
    type Code = ErrorCode;

    const DOMAIN: &'static str = "email-service.macro.com";

    fn grpc_code(code: ErrorCode) -> Code {
        match code {
            ErrorCode::InvalidRequest => Code::InvalidArgument,
            ErrorCode::NotFound => Code::NotFound,
            ErrorCode::Forbidden => Code::PermissionDenied,
            ErrorCode::Refused => Code::FailedPrecondition,
            ErrorCode::LimitReached => Code::ResourceExhausted,
            ErrorCode::Upstream | ErrorCode::Unavailable => Code::Unavailable,
            ErrorCode::Internal => Code::Internal,
        }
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
    /// Detail for logs and operators; never mail content or a user id.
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

/// A gRPC call to the email service that failed.
pub type EmailRpcError = RpcError<EmailErrors>;

/// What a caller needs of any implementation's error: the service's
/// [`ErrorCode`] and its message, when it answered one.
pub trait CallError: std::error::Error + Send + Sync + 'static {
    /// The service's code, when it answered one.
    fn code(&self) -> Option<ErrorCode>;

    /// The service's message with [`Self::code`], when it answered one.
    fn message(&self) -> Option<&str>;
}

impl CallError for ErrorResponse {
    fn code(&self) -> Option<ErrorCode> {
        Some(self.code)
    }

    fn message(&self) -> Option<&str> {
        Some(&self.message)
    }
}

impl CallError for EmailRpcError {
    fn code(&self) -> Option<ErrorCode> {
        RpcError::code(self)
    }

    fn message(&self) -> Option<&str> {
        match self {
            RpcError::Service { message, .. } => Some(message),
            RpcError::DeadlineExceeded
            | RpcError::Unavailable(_)
            | RpcError::Status { .. }
            | RpcError::InvalidAnswer(_) => None,
        }
    }
}
