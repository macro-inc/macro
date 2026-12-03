#![deny(missing_docs)]
//! The `soup_realtime` family: re-exports its layers as `domain`, `inbound` and `outbound`.
//! Depend on a layer crate directly when you need only one:
//! - `soup_realtime_core`: the domain: models, ports and services. No I/O.
//! - `soup_realtime_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `soup_realtime_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`soup_realtime_core`).
pub use soup_realtime_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`soup_realtime_inbound`).
pub use soup_realtime_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`soup_realtime_outbound`).
pub use soup_realtime_outbound as outbound;
