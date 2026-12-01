//! Ports of the usage ledger.

use super::models::{NewUsage, RecordError, RecordedUsage};

/// Where metered use is recorded.
pub trait UsageLedger: Send + Sync + 'static {
    /// Price the use with the price in effect at its `occurred_at` and append
    /// it, with its hour's rollup, in one transaction. Idempotent on its key:
    /// a repeat records nothing and answers the first record (`replayed`).
    /// Awaited, and an error is returned, never swallowed; on
    /// [`RecordError::Storage`] the producer retries with the same key.
    fn record(
        &self,
        usage: NewUsage,
    ) -> impl Future<Output = Result<RecordedUsage, RecordError>> + Send;
}
