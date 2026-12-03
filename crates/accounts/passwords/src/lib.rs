#![deny(missing_docs)]
//! The `passwords` family: re-exports its layers as `domain`, `inbound` and
//! `outbound`. Depend on a layer crate directly when you need only one:
//! - `passwords_core`: the domain: models, ports and services. No I/O.
//! - `passwords_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `passwords_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`passwords_core`).
pub use passwords_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`passwords_inbound`).
pub use passwords_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`passwords_outbound`).
pub use passwords_outbound as outbound;
