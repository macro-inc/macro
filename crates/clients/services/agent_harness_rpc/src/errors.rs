use std::borrow::Cow;

use macro_rpc::error::{ErrorCodes, RpcError};
use tonic::Code;

/// Domain error reasons for internal agent harness command forwarding.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, strum::Display, strum::IntoStaticStr, strum::EnumString,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    /// The request carried an invalid ID, malformed command, or internal-only command.
    InvalidArgument,
    /// The receiving replica does not own the session or does not hold the target harness socket.
    NotOwner,
    /// The receiving replica is draining and will not start new work.
    Draining,
    /// The session or harness has no live runtime connection.
    Disconnected,
    /// The session was not found.
    NotFound,
    /// Another live replica currently manages the session.
    ManagedElsewhere,
    /// The receiving replica lost its ownership fence while executing.
    FencedOut,
    /// The caller is not allowed to perform the operation.
    Forbidden,
    /// The session is archived.
    Archived,
    /// Included AI allowance exhausted.
    AdmissionAllowanceExhausted,
    /// Free plan monthly AI allowance exhausted.
    AdmissionFreeAllowanceExhausted,
    /// Overage spending cap reached.
    AdmissionOverageLimitReached,
    /// Overage payment failed.
    AdmissionOveragePaymentFailed,
    /// AI admission check was temporarily unavailable.
    AdmissionUnavailable,
    /// Queued control entry was not found.
    QueuedControlNotFound,
    /// Queued control entry is not editable.
    QueuedControlNotEditable,
    /// Edited queued prompt was empty.
    EmptyQueuedPrompt,
    /// Session control queue is full.
    ControlQueueFull,
    /// Named permission request is no longer pending.
    PermissionRequestNotFound,
    /// Requested permission option was not offered.
    PermissionOptionUnknown,
    /// Named elicitation is no longer pending.
    ElicitationNotPending,
    /// Caller or owner lacks access to the agent's registered runtime.
    NoRuntimeAccess,
    /// The agent's runtime or conversation context is temporarily unavailable.
    RuntimeUnavailable,
    /// Runtime ACP handshake or session load failed or timed out.
    Handshake,
    /// Session owner has no Cursor account connected.
    CursorNotConnected,
    /// Requested repository is not reachable for this user.
    RepositoryUnavailable,
    /// Command execution failed on the target replica.
    Failed,
}

/// Maps agent harness internal RPC error reasons to gRPC status codes.
#[derive(Debug)]
pub struct AgentHarnessErrors;

impl ErrorCodes for AgentHarnessErrors {
    type Code = ErrorCode;

    const DOMAIN: &'static str = "agent-harness.macro.com";

    fn grpc_code(code: ErrorCode) -> Code {
        match code {
            ErrorCode::InvalidArgument
            | ErrorCode::EmptyQueuedPrompt
            | ErrorCode::PermissionOptionUnknown => Code::InvalidArgument,
            ErrorCode::NotOwner
            | ErrorCode::ManagedElsewhere
            | ErrorCode::FencedOut
            | ErrorCode::Archived
            | ErrorCode::QueuedControlNotEditable
            | ErrorCode::PermissionRequestNotFound
            | ErrorCode::ElicitationNotPending
            | ErrorCode::RuntimeUnavailable
            | ErrorCode::Handshake
            | ErrorCode::CursorNotConnected
            | ErrorCode::RepositoryUnavailable => Code::FailedPrecondition,
            ErrorCode::Draining | ErrorCode::Disconnected | ErrorCode::AdmissionUnavailable => {
                Code::Unavailable
            }
            ErrorCode::NotFound | ErrorCode::QueuedControlNotFound => Code::NotFound,
            ErrorCode::Forbidden | ErrorCode::NoRuntimeAccess => Code::PermissionDenied,
            ErrorCode::AdmissionAllowanceExhausted
            | ErrorCode::AdmissionFreeAllowanceExhausted
            | ErrorCode::AdmissionOverageLimitReached
            | ErrorCode::AdmissionOveragePaymentFailed
            | ErrorCode::ControlQueueFull => Code::ResourceExhausted,
            ErrorCode::Failed => Code::Internal,
        }
    }

    fn invalid_argument() -> ErrorCode {
        ErrorCode::InvalidArgument
    }
}

/// A sanitized error response returned by server implementations.
#[derive(Debug, thiserror::Error)]
#[error("{code}: {message}")]
pub struct ErrorResponse {
    /// The reason reported to the calling replica.
    pub code: ErrorCode,
    /// Sanitized detail for logs and caller errors (never includes secrets).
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

/// An internal agent harness RPC failure.
pub type AgentHarnessRpcError = RpcError<AgentHarnessErrors>;
