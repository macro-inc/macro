#![deny(missing_docs)]
//! The `jev_classifier` family: re-exports its layers as `domain` and
//! `outbound`. Depend on a layer crate directly when you need only one:
//! - `jev_classifier_core`: the domain: models, ports and services. No I/O.
//! - `jev_classifier_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`jev_classifier_core`).
pub use jev_classifier_core as domain;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`jev_classifier_outbound`).
#[cfg(feature = "outbound")]
pub use jev_classifier_outbound as outbound;
