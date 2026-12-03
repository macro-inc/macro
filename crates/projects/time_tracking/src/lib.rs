#![deny(missing_docs)]
//! The `time_tracking` family: re-exports its layers as `domain`, `inbound` and
//! `outbound`. Depend on a layer crate directly when you need only one:
//! - `time_tracking_core`: the domain: models, ports and services. No I/O.
//! - `time_tracking_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `time_tracking_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`time_tracking_core`).
pub use time_tracking_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`time_tracking_inbound`).
#[cfg(feature = "inbound")]
pub use time_tracking_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`time_tracking_outbound`).
#[cfg(feature = "outbound")]
pub use time_tracking_outbound as outbound;
