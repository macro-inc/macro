#![deny(missing_docs)]
#![doc = include_str!("../README.md")]
//! Facade over the split `feature_flags` crates, kept so imports such as
//! `feature_flags::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `feature_flags_core`: the domain: models, ports and services. No I/O.
//! - `feature_flags_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`feature_flags_core`).
pub use feature_flags_core as domain;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`feature_flags_outbound`).
pub use feature_flags_outbound as outbound;

pub use domain::{FeatureFlags, FlagSnapshot, FlagValue, ServiceContext, ServiceFeatureFlags};
