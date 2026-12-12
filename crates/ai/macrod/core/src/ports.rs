//! Thin outbound port traits implemented by I/O adapters in `macrod_cli`.
//!
//! Keeping these ports sync or transport-agnostic lets `macrod_core` stay
//! 100% free of `tokio`, `reqwest`, `tungstenite`, `std::fs`, and `std::process`.

use std::path::Path;
use std::time::Duration;

use crate::adopted::AdoptedRecord;
use crate::domain::{AdoptedSessionId, TranscriptBatchLimit};
use crate::transcript::{ByteCursor, FrameError};

/// Persistence port for durable adopted-session records.
pub trait AdoptedStorePort: Send + Sync {
    type Error: std::error::Error + Send + Sync + 'static;

    fn save(&self, record: &AdoptedRecord) -> Result<(), Self::Error>;
    fn load(&self, id: AdoptedSessionId) -> Result<AdoptedRecord, Self::Error>;
    fn remove(&self, id: AdoptedSessionId) -> Result<(), Self::Error>;
    fn list(&self) -> Result<Vec<AdoptedRecord>, Self::Error>;
}

/// Filesystem read port for bounded JSONL transcript tailing.
pub trait TranscriptFilePort: Send + Sync {
    type Error: std::error::Error + Send + Sync + 'static;

    fn read_lines(
        &self,
        path: &Path,
        cursor: &mut ByteCursor,
        limit: TranscriptBatchLimit,
    ) -> Result<Vec<String>, TranscriptReadError<Self::Error>>;
}

/// Combined I/O and pure framing error returned by [`TranscriptFilePort`].
#[derive(Debug, thiserror::Error)]
pub enum TranscriptReadError<E> {
    #[error(transparent)]
    Frame(#[from] FrameError),
    #[error(transparent)]
    Io(E),
}

/// Transport-agnostic dial failure surfaced by a `RuntimeDialer` adapter
/// (WebSocket in Wave 1A; gRPC-with-WS-fallback in Wave 1B).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct DialError {
    pub retryable: bool,
    pub retry_after: Option<Duration>,
    pub message: String,
}

impl DialError {
    #[must_use]
    pub fn retryable(message: impl Into<String>, retry_after: Option<Duration>) -> Self {
        Self {
            retryable: true,
            retry_after,
            message: message.into(),
        }
    }

    #[must_use]
    pub fn fatal(message: impl Into<String>) -> Self {
        Self {
            retryable: false,
            retry_after: None,
            message: message.into(),
        }
    }
}
