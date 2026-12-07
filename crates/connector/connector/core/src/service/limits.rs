//! In-service rate limits on `Proxy::call`: a token bucket per user and one
//! per connection, checked before the credential is opened, so they also cap
//! how often one caller can make the vault decrypt.
//!
//! Per instance and in memory: with N instances a caller gets up to N times
//! the limit. Time is the service's clock (whole seconds), so a bucket
//! refills in one-second steps.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use crate::model::{Error, Result};

/// Calls one bucket allows: `burst` at once, refilled at `per_sec`. A
/// `per_sec` of 0 turns the bucket off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RateLimit {
    pub burst: u32,
    pub per_sec: u32,
}

/// The proxy's limits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RateLimits {
    /// Every call by one Macro user, across their connections.
    pub per_user: RateLimit,
    /// Every call on one connection, by anyone it belongs to.
    pub per_connection: RateLimit,
}

impl Default for RateLimits {
    /// 20 calls a second per user (bursts of 200), 10 per connection
    /// (bursts of 100): well above an agent's pace, well below a loop's.
    fn default() -> Self {
        RateLimits {
            per_user: RateLimit {
                burst: 200,
                per_sec: 20,
            },
            per_connection: RateLimit {
                burst: 100,
                per_sec: 10,
            },
        }
    }
}

/// Thousandths of a call, so refills need no floats.
const MILLI: u64 = 1_000;
/// Buckets kept per kind before full, idle ones are dropped.
const MAX_BUCKETS: usize = 100_000;

#[derive(Clone, Copy)]
struct Bucket {
    /// Milli-calls left.
    tokens: u64,
    /// When `tokens` was last brought up to date.
    at: u64,
}

/// One kind of bucket (per user or per connection), by key.
pub(super) struct Buckets {
    limit: RateLimit,
    buckets: Mutex<HashMap<String, Bucket>>,
}

impl Buckets {
    pub(super) fn new(limit: RateLimit) -> Self {
        Buckets {
            limit,
            buckets: Mutex::default(),
        }
    }

    /// Takes one call from `key`'s bucket at `now`, or says how many seconds
    /// until one is there (`RateLimited`).
    pub(super) fn take(&self, key: &str, now: u64) -> Result<()> {
        let RateLimit { burst, per_sec } = self.limit;
        if per_sec == 0 {
            return Ok(());
        }
        let capacity = u64::from(burst.max(1)) * MILLI;
        let refill = u64::from(per_sec) * MILLI;
        let mut buckets = self.buckets.lock().unwrap_or_else(PoisonError::into_inner);
        if buckets.len() >= MAX_BUCKETS {
            // A bucket idle long enough to be full again holds nothing.
            let full_after = capacity.div_ceil(refill);
            buckets.retain(|_, b| now.saturating_sub(b.at) < full_after);
        }
        let bucket = buckets.entry(key.to_owned()).or_insert(Bucket {
            tokens: capacity,
            at: now,
        });
        let elapsed = now.saturating_sub(bucket.at);
        bucket.tokens = bucket
            .tokens
            .saturating_add(elapsed.saturating_mul(refill))
            .min(capacity);
        bucket.at = now;
        if bucket.tokens >= MILLI {
            bucket.tokens -= MILLI;
            return Ok(());
        }
        let retry_after_secs = (MILLI - bucket.tokens).div_ceil(refill).max(1);
        Err(Error::RateLimited { retry_after_secs })
    }
}

/// The proxy's buckets.
pub(super) struct Limiter {
    users: Buckets,
    connections: Buckets,
}

impl Limiter {
    pub(super) fn new(limits: RateLimits) -> Self {
        Limiter {
            users: Buckets::new(limits.per_user),
            connections: Buckets::new(limits.per_connection),
        }
    }

    /// One call by `user` on `connection` at `now`: the connection's bucket,
    /// then the user's. A refused connection costs the user nothing.
    pub(super) fn take(&self, user: &str, connection: &str, now: u64) -> Result<()> {
        self.connections.take(connection, now)?;
        self.users.take(user, now)
    }
}

#[cfg(test)]
mod test;
