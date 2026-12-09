//! Port definitions (interfaces) for rate limiting.

use std::future::Future;

use rootcause::Report;

use crate::models::{
    ConcurrencyLease, ConcurrencyLimitConfig, RateLimitCheckResult, RateLimitConfig,
    RateLimitExceeded, RateLimitKey, RateLimitOk, RateLimitResult, TokenBucketConfig,
    TokenBucketResult,
};

/// Port for rate limiting operations.
pub trait RateLimitPort: Send + Sync + 'static {
    /// Atomically check and increment the rate limit counter.
    ///
    /// If the current count is below the limit, the counter is incremented and
    /// `Ok(current_count)` is returned. If the limit is already reached,
    /// `Err(RateLimitExceeded)` is returned without incrementing.
    ///
    /// The `RateLimitKey` is a hashed value - callers control what gets rate
    /// limited by constructing the key from relevant data.
    fn check(
        &self,
        key: RateLimitKey,
        config: RateLimitConfig,
    ) -> impl Future<Output = Result<RateLimitCheckResult, Report>> + Send;

    /// Decrement the rate limit counter for a key.
    ///
    /// Used to roll back a previously counted request when the action fails.
    fn decrement(&self, key: &RateLimitKey) -> impl Future<Output = Result<(), Report>> + Send;
}

/// Port for token-bucket rate limiting, shared by every process that uses the
/// same key.
pub trait TokenBucketPort: Send + Sync + 'static {
    /// Atomically refill the key's bucket for the time since it last gained a
    /// token, then take one token if any is left.
    fn take(
        &self,
        key: RateLimitKey,
        config: TokenBucketConfig,
    ) -> impl Future<Output = Result<TokenBucketResult, Report>> + Send;
}

/// Port for limits on actions that cost more than one each, such as a send
/// that counts once per recipient.
pub trait RateBudgetPort: Send + Sync + 'static {
    /// Atomically add `cost` to the window's count when all of it fits under
    /// the limit, returning the count afterwards.
    ///
    /// When it does not fit, nothing is added and `Err(RateLimitExceeded)`
    /// says how long until the window ends. A spend is not rolled back.
    fn spend(
        &self,
        key: RateLimitKey,
        config: RateLimitConfig,
        cost: u64,
    ) -> impl Future<Output = Result<Result<u64, RateLimitExceeded>, Report>> + Send;
}

/// The external facing service interface.
///
/// `check_rate_limit` atomically checks and increments the counter.
/// If the downstream action fails, call `rollback_ticket` to decrement.
pub trait RateLimitService: Send + Sync + 'static {
    /// Atomically check and increment the rate limit, returning a ticket on success.
    fn check_rate_limit(
        &self,
        key: RateLimitKey,
        config: RateLimitConfig,
    ) -> impl Future<Output = Result<RateLimitResult, Report>> + Send;

    /// Roll back a previously counted request when the action fails.
    fn rollback_ticket(
        &self,
        ticket: RateLimitOk,
    ) -> impl Future<Output = Result<(), Report>> + Send;
}

/// Port for limiting how many holders may hold a key at once, such as open
/// streams per credential.
///
/// Unlike [`RateLimitPort`], which counts actions in a window, each holder
/// holds a lease that it renews while it lives and releases when it ends; a
/// holder that dies without releasing stops counting when its lease lapses.
pub trait ConcurrencyLimitPort: Send + Sync + 'static {
    /// Acquire or renew `holder`'s lease on `key`.
    ///
    /// Idempotent: a holder that already has a live lease renews it and is
    /// never refused. A new holder is refused when `max_holders` other live
    /// leases exist.
    fn acquire(
        &self,
        key: &RateLimitKey,
        holder: &str,
        config: ConcurrencyLimitConfig,
    ) -> impl Future<Output = Result<ConcurrencyLease, Report>> + Send;

    /// Release `holder`'s lease on `key`. Releasing a lapsed or unknown lease
    /// is not an error.
    fn release(
        &self,
        key: &RateLimitKey,
        holder: &str,
    ) -> impl Future<Output = Result<(), Report>> + Send;
}
