#![deny(missing_docs)]
//! Facade over the split `routines` crates, kept so imports such as
//! `routines::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `routines_core`: the domain: models, ports and services. No I/O.
//! - `routines_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `routines_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// Validated routine commands and service capabilities.
pub use routines_core as domain;

/// AI tools available to MCP and embedded agents.
pub use routines_inbound as inbound;

/// HTTP implementation of the routine capability.
pub use routines_outbound as outbound;
