//! Errors of the log's use cases.

/// Why an emit, read or ack failed.
#[derive(Debug, thiserror::Error)]
pub enum TeammateEventError {
    /// The computer acked a seq the log never handed out.
    #[error("seq {seq} was never issued")]
    AckBeyondLog {
        /// The seq it acked.
        seq: u64,
    },
    /// Storage failed, or holds a row this build can't read.
    #[error("teammate event storage failed: {0:?}")]
    Internal(rootcause::Report),
}

impl TeammateEventError {
    /// Wrap a storage error.
    pub fn internal(error: impl std::error::Error + Send + Sync + 'static) -> Self {
        Self::Internal(rootcause::Report::new(error).into_dynamic())
    }
}
