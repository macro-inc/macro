#![deny(missing_docs)]
//! Facade over the split `entity_access_management` crates, kept so imports such as
//! `entity_access_management::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `entity_access_management_core`: the domain: models, ports and services. No I/O.
//! - `entity_access_management_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`entity_access_management_core`).
pub use entity_access_management_core as domain;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`entity_access_management_outbound`).
#[cfg(feature = "outbound")]
pub use entity_access_management_outbound as outbound;
