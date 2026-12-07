//! How the contract's [`ErrorCode`] travels over gRPC, and the errors the
//! SDK's implementations fail with.

use firecracker_host_api::{ErrorCode, ErrorResponse};
use macro_rpc::error::{ErrorCodes, RpcError};
use tonic::Code;

#[cfg(test)]
mod test;

/// The host API's [`ErrorCodes`]: each [`ErrorCode`] as a gRPC code and an
/// `ErrorInfo` reason (its string form) in the `firecracker-host.macro.com`
/// domain.
#[derive(Debug)]
pub struct HostErrors;

impl ErrorCodes for HostErrors {
    type Code = ErrorCode;

    const DOMAIN: &'static str = "firecracker-host.macro.com";

    fn grpc_code(code: ErrorCode) -> Code {
        match code {
            ErrorCode::NotFound => Code::NotFound,
            ErrorCode::GenerationMismatch | ErrorCode::ImageConflict => Code::AlreadyExists,
            ErrorCode::InvalidRequest => Code::InvalidArgument,
            ErrorCode::ImageMissing | ErrorCode::InvalidState | ErrorCode::GoldenInUse => {
                Code::FailedPrecondition
            }
            ErrorCode::GoldenNotReady | ErrorCode::GuestUnreachable => Code::Unavailable,
            ErrorCode::NoNetworkSlot => Code::ResourceExhausted,
            ErrorCode::Internal => Code::Internal,
        }
    }

    fn invalid_argument() -> ErrorCode {
        ErrorCode::InvalidRequest
    }
}

/// A gRPC call to the host agent that failed.
pub type HostRpcError = RpcError<HostErrors>;

/// What a caller needs of any implementation's error: the agent's
/// [`ErrorCode`], when it answered one.
pub trait CallError: std::error::Error + Send + Sync + 'static {
    /// The agent's code, when it answered one.
    fn code(&self) -> Option<ErrorCode>;
}

impl CallError for ErrorResponse {
    fn code(&self) -> Option<ErrorCode> {
        Some(self.code)
    }
}

impl CallError for HostRpcError {
    fn code(&self) -> Option<ErrorCode> {
        RpcError::code(self)
    }
}
