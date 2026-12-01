#![deny(missing_docs)]
//! Part of `feature_flags`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Implementations of the feature flag loading capability.

pub mod fake;
pub mod posthog;
pub mod posthog_local;
