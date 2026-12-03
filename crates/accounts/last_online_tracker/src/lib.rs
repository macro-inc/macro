//! The `last_online_tracker` family: re-exports its layers as `domain`,
//! `inbound` and `outbound`. Depend on a layer crate directly when you need
//! only one:
//! - `last_online_tracker_core`: the domain: models, ports and services. No I/O.
//! - `last_online_tracker_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `last_online_tracker_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`last_online_tracker_core`).
pub use last_online_tracker_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`last_online_tracker_inbound`).
pub use last_online_tracker_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`last_online_tracker_outbound`).
pub use last_online_tracker_outbound as outbound;
