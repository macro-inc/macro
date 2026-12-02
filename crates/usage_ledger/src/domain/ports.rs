//! Ports of the usage ledger.

use chrono::{DateTime, Utc};

use super::models::{ListPrice, NewUsage, RecordError, RecordedUsage, Sku, UsageScope, UsageTotal};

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

/// The prices SKUs are sold at.
pub trait UsagePrices: Send + Sync + 'static {
    /// The SKU's list price in effect at `at`; `None` when it is not sold
    /// then (no list price, or one with no customer price).
    fn list_price(
        &self,
        sku: Sku,
        at: DateTime<Utc>,
    ) -> impl Future<Output = Result<Option<ListPrice>, RecordError>> + Send;
}

/// Sums of recorded use.
pub trait UsageTotals: Send + Sync + 'static {
    /// The scope's use per SKU over the hours from `from`'s up to `to`
    /// (hours starting before `to`), from the hourly rollups: a teammate's
    /// month for its Costs and spending limit.
    fn totals(
        &self,
        scope: &UsageScope,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> impl Future<Output = Result<Vec<UsageTotal>, RecordError>> + Send;
}
