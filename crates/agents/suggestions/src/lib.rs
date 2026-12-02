#![deny(missing_docs)]
//! Facade over the split `suggestions` crates, kept so imports such as
//! `suggestions::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `suggestions_core`: the domain: models, ports and services. No I/O.
//! - `suggestions_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `suggestions_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`suggestions_core`).
pub use suggestions_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`suggestions_inbound`).
pub use suggestions_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`suggestions_outbound`).
pub use suggestions_outbound as outbound;

pub mod swagger;
