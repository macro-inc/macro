#![deny(missing_docs)]
//! Part of `rate_limit`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Outbound adapters.

pub mod redis;
/// Concurrency leases over a Redis sorted set.
pub mod redis_concurrency;
