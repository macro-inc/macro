#![deny(missing_docs)]
//! Facade over the split `harnesses` crates, kept so imports such as
//! `harnesses::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `harnesses_core`: the domain: models, ports and services. No I/O.
//! - `harnesses_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `harnesses_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// Domain models, ports, and service.
pub use harnesses_core as domain;

#[cfg(feature = "inbound")]
/// Inbound HTTP adapters.
pub use harnesses_inbound as inbound;

#[cfg(feature = "outbound")]
/// Postgres adapters.
pub use harnesses_outbound as outbound;
