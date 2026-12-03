#![deny(missing_docs)]
//! The `access_requests` family: re-exports its layers as `domain`, `inbound`
//! and `outbound`. Depend on a layer crate directly when you need only one:
//! - `access_requests_core`: the domain: models, ports and services. No I/O.
//! - `access_requests_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `access_requests_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`access_requests_core`).
pub use access_requests_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`access_requests_inbound`).
pub use access_requests_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`access_requests_outbound`).
pub use access_requests_outbound as outbound;
