//! Why a request failed: its code, which travels as the gRPC status's
//! `ErrorInfo` reason (`firecracker_host_rpc`), and a message.

use serde::{Deserialize, Serialize};

#[cfg(test)]
mod test;

/// Why a request failed. The client decides retries from the code alone.
/// Its string form (`GOLDEN_NOT_READY`) is its gRPC `ErrorInfo` reason.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Serialize,
    Deserialize,
    strum::Display,
    strum::IntoStaticStr,
    strum::EnumString,
    strum::EnumIter,
)]
#[serde(rename_all = "camelCase")]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    /// The computer does not exist on this host.
    NotFound,
    /// The computer exists for another control plane or generation.
    GenerationMismatch,
    /// The request is malformed or asks for what this host never offers;
    /// retrying it cannot succeed.
    InvalidRequest,
    /// The image is not installed on this host; retrying cannot succeed until
    /// it is.
    ImageMissing,
    /// The golden for this image and shape is still being built; retry.
    GoldenNotReady,
    /// Every network slot is taken; retry once a computer is destroyed.
    NoNetworkSlot,
    /// The action does not apply to the current power state (e.g. `unfreeze`
    /// of a stopped guest).
    InvalidState,
    /// The guest did not answer on vsock in time; retry.
    GuestUnreachable,
    /// The image exists on this host with other contents than asked for;
    /// image versions are immutable.
    ImageConflict,
    /// The golden still has clones or computers, or a golden build is
    /// under way; deleting it can succeed once neither holds.
    GoldenInUse,
    /// Anything else on the host; retry.
    Internal,
}

impl ErrorCode {
    /// Whether repeating the same request cannot succeed.
    pub fn is_permanent(self) -> bool {
        match self {
            Self::GenerationMismatch
            | Self::InvalidRequest
            | Self::ImageMissing
            | Self::ImageConflict => true,
            Self::NotFound
            | Self::GoldenNotReady
            | Self::NoNetworkSlot
            | Self::InvalidState
            | Self::GuestUnreachable
            | Self::GoldenInUse
            | Self::Internal => false,
        }
    }
}

/// A failed request: what the agent answers, and what the gRPC SDK's
/// server adapter turns into a status.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{code}: {message}")]
pub struct ErrorResponse {
    /// What went wrong, for the client's decisions.
    pub code: ErrorCode,
    /// Human-readable detail, for logs.
    pub message: String,
}
