#![deny(missing_docs)]
//! The `bots` family: re-exports its layers as `domain`, `inbound` and
//! `outbound`. Depend on a layer crate directly when you need only one:
//! - `bots_core`: the domain: models, ports and services. No I/O.
//! - `bots_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `bots_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// Domain models, ports, and service.
pub use bots_core as domain;

#[cfg(any(feature = "inbound", feature = "ai_tools"))]
/// Inbound HTTP and AI-tool adapters.
pub use bots_inbound as inbound;

#[cfg(feature = "outbound")]
/// Postgres adapters.
pub use bots_outbound as outbound;
