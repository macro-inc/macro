#![deny(missing_docs)]
//! Facade over the split `calendar_scheduling` crates, kept so imports such as
//! `calendar_scheduling::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `calendar_scheduling_core`: the domain: models, ports and services. No I/O.
//! - `calendar_scheduling_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `calendar_scheduling_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`calendar_scheduling_core`).
pub use calendar_scheduling_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`calendar_scheduling_inbound`).
#[cfg(any(feature = "inbound", feature = "ai_tools"))]
pub use calendar_scheduling_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`calendar_scheduling_outbound`).
#[cfg(any(feature = "postgres", feature = "calendar", feature = "client"))]
pub use calendar_scheduling_outbound as outbound;
