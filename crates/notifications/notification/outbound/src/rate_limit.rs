//! Redis-based rate limit adapter — re-exported from the [`rate_limit`] crate.

pub use {
    rate_limit_outbound::redis::RedisRateLimitAdapter,
    rate_limit_outbound::redis::RedisRateLimitOps,
};
