//! Rate limiting models.

use serde::{Deserialize, Serialize};
use std::hash::{Hash, Hasher};
use std::time::Duration;
use thiserror::Error;
use twox_hash::XxHash64;

/// Newtype for rate limit keys.
///
/// Callers control what gets rate limited by constructing a key from relevant
/// data (e.g., event type + sender email). The internal value is a hash.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RateLimitKey(Vec<u8>);

/// The builder struct for a [`RateLimitKey`].
/// Callers can either append values or finish the building.
pub struct RateLimitKeyBuilder(XxHash64);

impl RateLimitKeyBuilder {
    /// Finish the key building, returning a [`RateLimitKey`].
    pub fn finish(self) -> RateLimitKey {
        RateLimitKey(self.0.finish().to_le_bytes().to_vec())
    }

    /// Append a value to the builder.
    pub fn append<T: Hash>(self, input: &T) -> Self {
        let RateLimitKeyBuilder(mut hasher) = self;
        input.hash(&mut hasher);
        RateLimitKeyBuilder(hasher)
    }
}

impl RateLimitKey {
    /// Create a rate limit key by hashing the input string.
    pub fn from_str_hashed<T: Hash>(input: &T) -> Self {
        Self::builder(input).finish()
    }

    /// Create a builder from an initial value.
    pub fn builder<T: Hash>(input: &T) -> RateLimitKeyBuilder {
        let mut hasher = XxHash64::with_seed(0);
        input.hash(&mut hasher);
        RateLimitKeyBuilder(hasher)
    }

    /// Get the internal bytes.
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    /// Convert to a hex string for use as a cache key.
    pub fn to_hex_string(&self) -> String {
        hex::encode(&self.0)
    }
}

/// The result of checking the rate limit
pub type RateLimitResult = Result<RateLimitOk, RateLimitExceeded>;

/// The counted value returned by a port, before the service builds its ticket.
pub type RateLimitCheckResult = Result<u64, RateLimitExceeded>;

/// The Ok value for passing the rate limit
#[derive(Debug)]
pub struct RateLimitOk {
    /// the current count of the rate limit key
    #[allow(dead_code)]
    pub(crate) current_count: u64,
    /// the key that was used to create this value
    pub(crate) key: RateLimitKey,
    /// the config that was used to create this value
    #[expect(dead_code)]
    pub(crate) config: RateLimitConfig,
}

#[cfg(feature = "testing")]
impl RateLimitOk {
    /// function which should only be used in downstream tests
    /// constructs the value from raw parts
    pub fn new_testing_value(
        current_count: u64,
        key: RateLimitKey,
        config: RateLimitConfig,
    ) -> Self {
        RateLimitOk {
            current_count,
            key,
            config,
        }
    }
}

/// Error returned when a rate limit is exceeded.
#[derive(Debug, Error, Clone, Copy)]
#[error(
    "Rate limit key was exceeded. Current count is {current_count} but max count is {max_count}"
)]
pub struct RateLimitExceeded {
    /// The current count.
    pub current_count: u64,
    /// The maximum allowed count.
    pub max_count: u64,
    /// How long until the rate limit window expires.
    pub retry_after: Duration,
}

/// Configuration for rate limiting.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RateLimitConfig {
    /// Maximum number of actions allowed in the window.
    pub max_count: u64,
    /// Time window for rate limiting.
    pub window: Duration,
}

/// A token bucket: up to `capacity` actions at once, then one more every
/// `refill_interval`, so bursts pass while the sustained rate is bounded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TokenBucketConfig {
    /// Most tokens the bucket holds, and how many a new bucket starts with.
    pub capacity: u64,
    /// How long the bucket takes to gain one token.
    pub refill_interval: Duration,
}

/// What taking one token from a bucket came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenBucketResult {
    /// A token was taken, and `remaining` are left.
    Taken {
        /// Tokens left after this one.
        remaining: u64,
    },
    /// The bucket was empty; it gains its next token after `retry_after`.
    Empty {
        /// How long until the bucket gains a token.
        retry_after: Duration,
    },
}

impl RateLimitConfig {
    /// Create a new rate limit config.
    pub fn new(max_count: u64, window: Duration) -> Self {
        Self { max_count, window }
    }

    /// Rate limit for channel invites: 10 per hour.
    pub fn channel_invite() -> Self {
        Self::new(10, Duration::from_secs(3600))
    }

    /// Rate limit for team invites: 5 per hour.
    pub fn team_invite() -> Self {
        Self::new(5, Duration::from_secs(3600))
    }
}

/// Outcome of asking for a concurrency lease.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConcurrencyLease {
    /// The holder has a lease (newly acquired or renewed).
    Held,
    /// The key already has `max_holders` live leases held by others.
    Exceeded {
        /// Live leases on the key.
        current: u64,
        /// The configured maximum.
        max_holders: u64,
    },
}

/// Configuration for a concurrency limit: at most `max_holders` live leases
/// per key, each lapsing `lease` after its last renewal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConcurrencyLimitConfig {
    /// Maximum live leases per key.
    pub max_holders: u64,
    /// How long a lease lives without renewal. A holder that dies stops
    /// counting once its lease lapses.
    pub lease: Duration,
}
