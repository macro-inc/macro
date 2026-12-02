#![deny(missing_docs)]
//! Facade over the split `suggestion_generation` crates, kept so imports such as
//! `suggestion_generation::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `suggestion_generation_core`: the domain: models, ports and services. No I/O.
//! - `suggestion_generation_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `suggestion_generation_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`suggestion_generation_core`).
pub use suggestion_generation_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`suggestion_generation_inbound`).
pub use suggestion_generation_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`suggestion_generation_outbound`).
pub use suggestion_generation_outbound as outbound;

pub mod swagger;
