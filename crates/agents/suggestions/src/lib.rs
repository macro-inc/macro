#![deny(missing_docs)]
//! The `suggestions` family: re-exports its layers as `domain`, `inbound` and
//! `outbound`. Depend on a layer crate directly when you need only one:
//! - `suggestions_core`: the domain: models, ports and services. No I/O.
//! - `suggestions_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `suggestions_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`suggestions_core`).
pub use suggestions_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`suggestions_inbound`).
pub use suggestions_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`suggestions_outbound`).
pub use suggestions_outbound as outbound;
