#![deny(missing_docs)]
#![doc = include_str!("../README.md")]
//! The `feature_flags` family: re-exports its layers as `domain` and
//! `outbound`. Depend on a layer crate directly when you need only one:
//! - `feature_flags_core`: the domain: models, ports and services. No I/O.
//! - `feature_flags_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`feature_flags_core`).
pub use feature_flags_core as domain;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`feature_flags_outbound`).
pub use feature_flags_outbound as outbound;

pub use domain::{FeatureFlags, FlagSnapshot, FlagValue, ServiceContext, ServiceFeatureFlags};
