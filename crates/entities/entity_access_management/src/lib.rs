#![deny(missing_docs)]
//! The `entity_access_management` family: re-exports its layers as `domain` and
//! `outbound`. Depend on a layer crate directly when you need only one:
//! - `entity_access_management_core`: the domain: models, ports and services. No I/O.
//! - `entity_access_management_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`entity_access_management_core`).
pub use entity_access_management_core as domain;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`entity_access_management_outbound`).
#[cfg(feature = "outbound")]
pub use entity_access_management_outbound as outbound;
