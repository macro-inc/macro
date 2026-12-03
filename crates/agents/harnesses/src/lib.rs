#![deny(missing_docs)]
//! The `harnesses` family: re-exports its layers as `domain`, `inbound` and
//! `outbound`. Depend on a layer crate directly when you need only one:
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
