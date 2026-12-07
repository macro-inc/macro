//! One error model for every service: a domain error code travels as a
//! gRPC code (coarse, for proxies and generic tools) plus a
//! `google.rpc.ErrorInfo` detail whose `reason` names the exact domain code
//! and whose `domain` names the service (AIP-193). A client turns a status
//! back into an [`RpcError`]: the domain code when the service answered one,
//! otherwise what the transport said.

use std::collections::HashMap;

use tonic::{Code, Status};
use tonic_types::{ErrorDetails, StatusExt};

use crate::convert::ConversionError;

#[cfg(test)]
mod test;

/// A service's error codes and how each travels. Implemented once per
/// service, on a marker type.
pub trait ErrorCodes: std::fmt::Debug + Send + Sync + 'static {
    /// The domain's code. Its string form is its `ErrorInfo.reason`, in
    /// `SCREAMING_SNAKE_CASE`, parsed back with `FromStr`: derive strum's
    /// `Display`, `IntoStaticStr` and `EnumString` with
    /// `#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]`.
    type Code: Copy
        + Eq
        + std::fmt::Debug
        + std::fmt::Display
        + Into<&'static str>
        + std::str::FromStr
        + Send
        + Sync
        + 'static;

    /// `ErrorInfo.domain` of every error the service answers, e.g.
    /// `firecracker-host.macro.com`: a status from anything else (a proxy,
    /// another service) is never read as one of its codes.
    const DOMAIN: &'static str;

    /// The gRPC code of `code`. Several domain codes may share one.
    fn grpc_code(code: Self::Code) -> Code;

    /// What the service answers for a request that does not convert
    /// (a [`ConversionError`]).
    fn invalid_argument() -> Self::Code;
}

/// The status a server answers for a domain error.
pub fn error_status<Codes: ErrorCodes>(code: Codes::Code, message: impl Into<String>) -> Status {
    Status::with_error_details(
        Codes::grpc_code(code),
        message,
        ErrorDetails::with_error_info(code.into(), Codes::DOMAIN, HashMap::new()),
    )
}

/// The status a server answers for a request that does not convert.
pub fn invalid_argument<Codes: ErrorCodes>(error: &ConversionError) -> Status {
    error_status::<Codes>(Codes::invalid_argument(), error.to_string())
}

/// The domain code in `status`, when the service answered one.
pub fn error_code<Codes: ErrorCodes>(status: &Status) -> Option<Codes::Code> {
    let info = status.get_details_error_info()?;
    if info.domain != Codes::DOMAIN {
        return None;
    }
    info.reason.parse().ok()
}

/// A call that failed, as its client sees it.
#[derive(Debug, thiserror::Error)]
pub enum RpcError<Codes: ErrorCodes> {
    /// The service answered one of its domain errors.
    #[error("{code}: {message}")]
    Service {
        /// The domain code.
        code: Codes::Code,
        /// Its detail, for logs.
        message: String,
    },
    /// The call's deadline passed, on either side.
    #[error("deadline exceeded")]
    DeadlineExceeded,
    /// The service could not be reached (after retries, for an idempotent
    /// call).
    #[error("unavailable: {0}")]
    Unavailable(String),
    /// Any other status, without a domain code: the transport, a proxy, an
    /// RPC the server does not serve, or a bug.
    #[error("answered {code:?}: {message}")]
    Status {
        /// The gRPC code.
        code: Code,
        /// Its message.
        message: String,
    },
    /// The service answered something its contract does not allow.
    #[error("answer outside the contract: {0}")]
    InvalidAnswer(#[from] ConversionError),
}

impl<Codes: ErrorCodes> RpcError<Codes> {
    /// The error `status` reports. `deadline_passed` says whether the
    /// caller's own deadline is behind it: a server past a deadline cancels
    /// the call (the gRPC spec lets it answer `CANCELLED`), which the caller
    /// sees as its deadline passing.
    pub fn from_status(status: &Status, deadline_passed: bool) -> Self {
        if let Some(code) = error_code::<Codes>(status) {
            return Self::Service {
                code,
                message: status.message().to_owned(),
            };
        }
        match status.code() {
            Code::DeadlineExceeded => Self::DeadlineExceeded,
            Code::Cancelled if deadline_passed => Self::DeadlineExceeded,
            Code::Unavailable => Self::Unavailable(status.message().to_owned()),
            code => Self::Status {
                code,
                message: status.message().to_owned(),
            },
        }
    }

    /// The domain code, when the service answered one.
    pub fn code(&self) -> Option<Codes::Code> {
        match self {
            Self::Service { code, .. } => Some(*code),
            Self::DeadlineExceeded
            | Self::Unavailable(_)
            | Self::Status { .. }
            | Self::InvalidAnswer(_) => None,
        }
    }

    /// The gRPC code the error stands for, for spans.
    pub fn grpc_code(&self) -> Code {
        match self {
            Self::Service { code, .. } => Codes::grpc_code(*code),
            Self::DeadlineExceeded => Code::DeadlineExceeded,
            Self::Unavailable(_) => Code::Unavailable,
            Self::Status { code, .. } => *code,
            Self::InvalidAnswer(_) => Code::Internal,
        }
    }
}

/// Whether a failed call may be sent again: `UNAVAILABLE` without a
/// domain code. That covers a call that never reached the service (no
/// connection, a load-shed refusal) but also one whose connection was lost
/// after it was sent, which the service may have acted on: sending it again
/// is safe only because only calls marked idempotent are retried. A domain
/// code that asks for a retry (a resource still being built, say) is the
/// caller's to pace.
pub(crate) fn never_reached<Codes: ErrorCodes>(status: &Status) -> bool {
    status.code() == Code::Unavailable && error_code::<Codes>(status).is_none()
}
