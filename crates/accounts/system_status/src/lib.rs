#![deny(missing_docs)]
//! Facade over the split `system_status` crates, kept so imports such as
//! `system_status::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `system_status_core`: the domain: models, ports and services. No I/O.
//! - `system_status_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `system_status_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`system_status_core`).
pub use system_status_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`system_status_inbound`).
#[cfg(feature = "inbound")]
pub use system_status_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`system_status_outbound`).
#[cfg(feature = "outbound")]
pub use system_status_outbound as outbound;
