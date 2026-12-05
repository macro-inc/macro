#![deny(missing_docs)]
//! Generic rate limiting library.
//!
//! Provides models, the [`ports::RateLimitPort`] contract, and the check/rollback
//! service. Redis and HTTP adapters live in sibling crates.
//!
//! Domain layer: models and port definitions.

pub mod models;
pub mod ports;
/// Default [`ports::RateLimitService`] implementation.
pub mod service;

pub use models::{
    RateLimitCheckResult, RateLimitConfig, RateLimitExceeded, RateLimitKey, RateLimitKeyBuilder,
    RateLimitResult, TokenBucketConfig, TokenBucketResult,
};
pub use ports::{RateBudgetPort, RateLimitPort, RateLimitService, TokenBucketPort};
pub use service::RateLimitServiceImpl;
