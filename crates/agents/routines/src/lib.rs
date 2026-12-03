#![deny(missing_docs)]
//! The `routines` family: re-exports its layers as `domain`, `inbound` and
//! `outbound`. Depend on a layer crate directly when you need only one:
//! - `routines_core`: the domain: models, ports and services. No I/O.
//! - `routines_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `routines_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// Validated routine commands and service capabilities.
pub use routines_core as domain;

/// AI tools available to MCP and embedded agents.
pub use routines_inbound as inbound;

/// HTTP implementation of the routine capability.
pub use routines_outbound as outbound;
