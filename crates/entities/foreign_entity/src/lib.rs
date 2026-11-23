#![deny(missing_docs)]
//! Facade over the split `foreign_entity` crates, kept so imports such as
//! `foreign_entity::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `foreign_entity_core`: the domain: models, ports and services. No I/O.
//! - `foreign_entity_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `foreign_entity_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`foreign_entity_core`).
pub use foreign_entity_core as domain;

/// Inbound adapters for serving foreign entity APIs.
#[cfg(feature = "inbound")]
pub use foreign_entity_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`foreign_entity_outbound`).
#[cfg(feature = "outbound")]
pub use foreign_entity_outbound as outbound;
