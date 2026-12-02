#![deny(missing_docs)]
//! Facade over the split `jev_classifier` crates, kept so imports such as
//! `jev_classifier::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `jev_classifier_core`: the domain: models, ports and services. No I/O.
//! - `jev_classifier_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`jev_classifier_core`).
pub use jev_classifier_core as domain;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`jev_classifier_outbound`).
#[cfg(feature = "outbound")]
pub use jev_classifier_outbound as outbound;
