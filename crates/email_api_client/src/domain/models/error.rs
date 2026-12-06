use std::time::Duration;

use thiserror::Error;

pub use models_email::service::message::SendRejectionReason;

/// A rate-limit decision made before a provider request is attempted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RateLimitRefusal {
    /// Delay suggested before retrying, when one is known.
    pub retry_after: Option<Duration>,
    /// The request gate's limit that refused it, when a gate decided.
    pub limit: Option<GateLimit>,
}

impl RateLimitRefusal {
    /// Creates a rate-limit refusal with an optional retry delay.
    pub fn new(retry_after: Option<Duration>) -> Self {
        Self {
            retry_after,
            limit: None,
        }
    }

    /// A refusal by a request gate's `limit`.
    pub fn by(limit: GateLimit, retry_after: Option<Duration>) -> Self {
        Self {
            retry_after,
            limit: Some(limit),
        }
    }
}

/// A provider-neutral failure from an email API capability.
#[derive(Debug, Clone, Error, PartialEq, Eq)]
pub enum EmailApiError {
    /// The request was refused by local quota policy or the provider.
    #[error("email provider rate limit exceeded")]
    RateLimited {
        /// Delay suggested before retrying, when one is known.
        retry_after: Option<Duration>,
        /// Whether the refusal came from local policy or the provider itself.
        origin: RateLimitOrigin,
    },
    /// The provider grant must be reauthorized.
    #[error("email provider authorization is required")]
    AuthRequired,
    /// The provider refused the operation despite valid authentication.
    #[error("email provider operation is forbidden")]
    Forbidden,
    /// The requested provider resource does not exist.
    #[error("email provider resource was not found")]
    NotFound,
    /// The operation conflicts with existing provider state.
    #[error("email provider state conflict")]
    Conflict,
    /// The incremental synchronization cursor is too old to use.
    #[error("email synchronization cursor is outdated")]
    OutdatedCursor,
    /// A transport or provider failure that may succeed when retried.
    #[error("transient email provider failure: {message}")]
    Transient {
        /// A sanitized diagnostic suitable for logs.
        message: String,
    },
    /// No access token could be obtained right now, so no provider request was
    /// made. Retrying may succeed.
    #[error("email provider credentials are temporarily unavailable: {message}")]
    CredentialsUnavailable {
        /// A sanitized diagnostic suitable for logs.
        message: String,
    },
    /// Full message content exceeds the supported download size.
    #[error("This message is too large to open in Macro (over 25 MB).")]
    ContentTooLarge,
    /// A deterministic failure that should not be retried unchanged.
    #[error("permanent email provider failure: {message}")]
    Permanent {
        /// A sanitized diagnostic suitable for logs.
        message: String,
    },
    /// Submission definitively failed before the provider accepted message data.
    /// Explicit refusals and typed pre-DATA connection failures permit editing;
    /// a generic service outage or malformed success cannot establish this fact.
    #[error("email could not be submitted: {message}")]
    SendRejected {
        /// Closed non-submission evidence for recovery copy and retry policy.
        reason: SendRejectionReason,
        /// Command refusal details, when the provider reported them.
        refusal: Option<models_email::service::message::SubmissionRefusal>,
        /// A sanitized diagnostic suitable for logs.
        message: String,
    },
}

impl EmailApiError {
    /// Returns whether retrying the same operation may succeed.
    pub fn is_transient(&self) -> bool {
        matches!(
            self,
            Self::RateLimited { .. } | Self::Transient { .. } | Self::CredentialsUnavailable { .. }
        )
    }
}

/// Where a rate-limit refusal originated.
///
/// Callers use this to distinguish a local refusal (no provider request was
/// made, so the mailbox needs no cooldown) from the provider itself throttling
/// the request. Both defer the work; neither drops it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RateLimitOrigin {
    /// Refused by local quota policy before any provider call was made.
    Local,
    /// Refused by a shared per-mailbox request gate (Gmail's or Microsoft's)
    /// before any provider call was made, naming the limit that refused it.
    Gate(GateLimit),
    /// The provider itself throttled the request.
    Provider {
        /// The provider refused because the mailbox had too many requests in
        /// flight at once, rather than for a quota.
        concurrency: bool,
    },
}

/// The per-mailbox gate limit that refused a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GateLimit {
    /// The mailbox spent its request allowance for the current window.
    Window,
    /// The mailbox already has its maximum number of requests in flight.
    Concurrency,
    /// The mailbox is cooling down after the provider throttled it.
    Cooldown,
}

impl From<RateLimitRefusal> for EmailApiError {
    fn from(refusal: RateLimitRefusal) -> Self {
        Self::RateLimited {
            retry_after: refusal.retry_after,
            origin: refusal
                .limit
                .map_or(RateLimitOrigin::Local, RateLimitOrigin::Gate),
        }
    }
}

#[cfg(test)]
mod test;
