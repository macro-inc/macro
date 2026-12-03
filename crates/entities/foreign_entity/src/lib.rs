#![deny(missing_docs)]
//! The `foreign_entity` family: re-exports its layers as `domain`, `inbound`
//! and `outbound`. Depend on a layer crate directly when you need only one:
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
