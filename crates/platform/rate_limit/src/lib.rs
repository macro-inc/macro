#![deny(missing_docs)]
//! Facade over the split `rate_limit` crates, kept so imports such as
//! `rate_limit::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `rate_limit_core`: the domain: models, ports and services. No I/O.
//! - `rate_limit_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `rate_limit_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`rate_limit_core`).
pub use rate_limit_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`rate_limit_inbound`).
#[cfg(feature = "axum")]
pub use rate_limit_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`rate_limit_outbound`).
pub use rate_limit_outbound as outbound;

// Re-export key types at crate root for convenience.
pub use domain::models::{
    RateLimitCheckResult, RateLimitConfig, RateLimitExceeded, RateLimitKey, RateLimitKeyBuilder,
    RateLimitResult, TokenBucketConfig, TokenBucketResult,
};

pub use domain::ports::{RateBudgetPort, RateLimitPort, RateLimitService, TokenBucketPort};

pub use domain::service::RateLimitServiceImpl;

pub use outbound::redis::{
    RedisRateBudgetOps, RedisRateLimitAdapter, RedisRateLimitOps, RedisTokenBucketOps,
};
