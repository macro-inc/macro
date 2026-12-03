#![recursion_limit = "256"]
//! The `memory` family: re-exports its layers as `domain`, `inbound` and
//! `outbound`. Depend on a layer crate directly when you need only one:
//! - `memory_core`: the domain: models, ports and services. No I/O.
//! - `memory_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `memory_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`memory_core`).
pub use memory_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`memory_inbound`).
pub use memory_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`memory_outbound`).
pub use memory_outbound as outbound;
