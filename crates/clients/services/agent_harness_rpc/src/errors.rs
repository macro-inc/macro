//! The API's error codes, how each travels over gRPC, and the errors the
//! SDK's implementations fail with.

use macro_rpc::error::{ErrorCodes, RpcError};
use tonic::Code;

/// Why the harness refused or failed a call. Its string form is its
/// `ErrorInfo` reason.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, strum::Display, strum::IntoStaticStr, strum::EnumString,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    /// No repo for this agent.
    NotFound,
    /// The agent's repo belongs to another team.
    TeamMismatch,
    /// The token does not match the repo's.
    InvalidToken,
    /// The persona seed names no creator to own the agent.
    MissingCreator,
    /// The user is not an agent teammate.
    NotAnAgent,
    /// The request is malformed.
    InvalidRequest,
    /// A connection is in a state this call cannot change: its owner has to
    /// sign in again first.
    Conflict,
    /// The repo or the harness is busy; retry shortly.
    Busy,
    /// The harness failed.
    Internal,
}

/// The API's [`ErrorCodes`]: each [`ErrorCode`] as a gRPC code, its
/// `ErrorInfo` reason in the `agent-harness-service.macro.com` domain.
#[derive(Debug)]
pub struct HarnessErrors;

impl ErrorCodes for HarnessErrors {
    type Code = ErrorCode;

    const DOMAIN: &'static str = "agent-harness-service.macro.com";

    fn grpc_code(code: ErrorCode) -> Code {
        match code {
            ErrorCode::NotFound => Code::NotFound,
            ErrorCode::TeamMismatch
            | ErrorCode::MissingCreator
            | ErrorCode::NotAnAgent
            | ErrorCode::Conflict => Code::FailedPrecondition,
            ErrorCode::InvalidToken => Code::PermissionDenied,
            ErrorCode::InvalidRequest => Code::InvalidArgument,
            ErrorCode::Busy => Code::Unavailable,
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
    /// Detail for logs; never a secret or user content.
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

/// A gRPC call to the harness that failed.
pub type HarnessRpcError = RpcError<HarnessErrors>;

/// What a caller needs of any implementation's error: the harness's
/// [`ErrorCode`], when it answered one.
pub trait CallError: std::error::Error + Send + Sync + 'static {
    /// The harness's code, when it answered one.
    fn code(&self) -> Option<ErrorCode>;
}

impl CallError for ErrorResponse {
    fn code(&self) -> Option<ErrorCode> {
        Some(self.code)
    }
}

impl CallError for HarnessRpcError {
    fn code(&self) -> Option<ErrorCode> {
        RpcError::code(self)
    }
}
