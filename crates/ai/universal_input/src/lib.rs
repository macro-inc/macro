#![deny(missing_docs)]
//! Facade over the split `universal_input` crates, kept so imports such as
//! `universal_input::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `universal_input_core`: the domain: models, ports and services. No I/O.
//! - `universal_input_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `universal_input_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`universal_input_core`).
pub use universal_input_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`universal_input_inbound`).
pub use universal_input_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`universal_input_outbound`).
pub use universal_input_outbound as outbound;
