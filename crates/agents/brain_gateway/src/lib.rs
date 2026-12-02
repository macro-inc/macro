#![deny(missing_docs)]
//! Facade over the split `brain_gateway` crates, kept so imports such as
//! `brain_gateway::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `brain_gateway_core`: the domain: models, ports and services. No I/O.
//! - `brain_gateway_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `brain_gateway_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`brain_gateway_core`).
pub use brain_gateway_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`brain_gateway_inbound`).
pub use brain_gateway_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`brain_gateway_outbound`).
pub use brain_gateway_outbound as outbound;
