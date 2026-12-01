#![deny(missing_docs)]
//! Facade over the split `cognition` crates, kept so imports such as
//! `cognition::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `cognition_core`: the domain: models, ports and services. No I/O.
//! - `cognition_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `cognition_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`cognition_core`).
pub use cognition_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`cognition_inbound`).
pub use cognition_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`cognition_outbound`).
pub use cognition_outbound as outbound;
