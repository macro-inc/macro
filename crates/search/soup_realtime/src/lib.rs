#![deny(missing_docs)]
//! Facade over the split `soup_realtime` crates. New code should depend on the layer
//! it needs:
//! - `soup_realtime_core`: the domain: models, ports and services. No I/O.
//! - `soup_realtime_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `soup_realtime_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`soup_realtime_core`).
pub use soup_realtime_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`soup_realtime_inbound`).
pub use soup_realtime_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`soup_realtime_outbound`).
pub use soup_realtime_outbound as outbound;
