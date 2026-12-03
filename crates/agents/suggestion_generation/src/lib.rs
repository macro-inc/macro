#![deny(missing_docs)]
//! The `suggestion_generation` family: re-exports its layers as `domain`,
//! `inbound` and `outbound`. Depend on a layer crate directly when you need
//! only one:
//! - `suggestion_generation_core`: the domain: models, ports and services. No I/O.
//! - `suggestion_generation_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `suggestion_generation_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`suggestion_generation_core`).
pub use suggestion_generation_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`suggestion_generation_inbound`).
pub use suggestion_generation_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`suggestion_generation_outbound`).
pub use suggestion_generation_outbound as outbound;
