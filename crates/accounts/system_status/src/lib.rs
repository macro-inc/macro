#![deny(missing_docs)]
//! The `system_status` family: re-exports its layers as `domain`, `inbound` and
//! `outbound`. Depend on a layer crate directly when you need only one:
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
