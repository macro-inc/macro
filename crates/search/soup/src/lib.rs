#![deny(missing_docs)]
//! Facade over the split `soup` crates, kept so imports such as
//! `soup::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `soup_core`: the domain: models, ports and services. No I/O.
//! - `soup_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `soup_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// Domain models, ports, and service implementation for soup queries.
pub use soup_core as domain;

#[cfg(any(feature = "inbound", feature = "ai_tools"))]
/// Inbound HTTP and AI-tool adapters for the soup service.
pub use soup_inbound as inbound;

#[cfg(feature = "outbound")]
/// Outbound persistence adapters for the soup service.
pub use soup_outbound as outbound;
