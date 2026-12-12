//! The API's error codes, how each travels over gRPC, and how the trait's
//! errors map to and from them.

use code_execution_environment_core::{CheckError, StartError};
use macro_rpc::error::{ErrorCodes, RpcError, error_status};
use tonic::{Code, Status};

/// Why the code execution service refused a call. Its string form is its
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
    /// Every run slot or check place is taken; another host may have one.
    Busy,
    /// The request is malformed or names destinations the service refuses.
    InvalidRequest,
    /// A check's source is empty or oversized.
    InvalidSource,
    /// The service can't take work now (starting, stopping, unhealthy).
    Unavailable,
    /// The service failed.
    Internal,
}

/// The API's [`ErrorCodes`]: each [`ErrorCode`] as a gRPC code, its
/// `ErrorInfo` reason in the `code-execution-service.macro.com` domain.
#[derive(Debug)]
pub struct CodeExecutionErrors;

impl ErrorCodes for CodeExecutionErrors {
    type Code = ErrorCode;

    const DOMAIN: &'static str = "code-execution-service.macro.com";

    fn grpc_code(code: ErrorCode) -> Code {
        match code {
            ErrorCode::Busy => Code::ResourceExhausted,
            ErrorCode::InvalidRequest | ErrorCode::InvalidSource => Code::InvalidArgument,
            ErrorCode::Unavailable => Code::Unavailable,
            ErrorCode::Internal => Code::Internal,
        }
    }

    fn invalid_argument() -> ErrorCode {
        ErrorCode::InvalidRequest
    }
}

/// A gRPC call to the code execution service that failed.
pub type CodeExecutionRpcError = RpcError<CodeExecutionErrors>;

/// The status the server answers for a run that never started.
pub(crate) fn start_status(error: &StartError) -> Status {
    let code = match error {
        StartError::Busy => ErrorCode::Busy,
        StartError::Unavailable => ErrorCode::Unavailable,
        StartError::InvalidRequest(_) => ErrorCode::InvalidRequest,
    };
    error_status::<CodeExecutionErrors>(code, error.to_string())
}

/// The status the server answers for a check that couldn't decide.
pub(crate) fn check_status(error: CheckError) -> Status {
    let code = match error {
        CheckError::InvalidSource => ErrorCode::InvalidSource,
        CheckError::Busy => ErrorCode::Busy,
        CheckError::Internal => ErrorCode::Internal,
        CheckError::Unavailable => ErrorCode::Unavailable,
    };
    error_status::<CodeExecutionErrors>(code, error.to_string())
}

/// What a run that failed to start reports to its caller. Only the
/// service's own `BUSY` and `INVALID_REQUEST` keep their meaning; anything
/// else (a transport failure, a deadline, a status without a domain code,
/// an answer outside the contract) is the service being unavailable.
pub(crate) fn start_error(error: &CodeExecutionRpcError) -> StartError {
    match error.code() {
        Some(ErrorCode::Busy) => StartError::Busy,
        Some(ErrorCode::InvalidRequest | ErrorCode::InvalidSource) => {
            StartError::InvalidRequest("refused by the code execution service")
        }
        Some(ErrorCode::Unavailable | ErrorCode::Internal) | None => StartError::Unavailable,
    }
}

/// What a check that failed reports to its caller: the service's codes as
/// they are; a deadline as the checker running out of time (`Internal`);
/// anything else as the service being unavailable.
pub(crate) fn check_error(error: &CodeExecutionRpcError) -> CheckError {
    match error {
        RpcError::Service { code, .. } => match code {
            ErrorCode::Busy => CheckError::Busy,
            ErrorCode::InvalidRequest | ErrorCode::InvalidSource => CheckError::InvalidSource,
            ErrorCode::Internal => CheckError::Internal,
            ErrorCode::Unavailable => CheckError::Unavailable,
        },
        RpcError::DeadlineExceeded => CheckError::Internal,
        RpcError::Unavailable(_) | RpcError::Status { .. } | RpcError::InvalidAnswer(_) => {
            CheckError::Unavailable
        }
    }
}
