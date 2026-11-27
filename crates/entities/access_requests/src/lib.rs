#![deny(missing_docs)]
//! Facade over the split `access_requests` crates, kept so imports such as
//! `access_requests::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `access_requests_core`: the domain: models, ports and services. No I/O.
//! - `access_requests_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `access_requests_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`access_requests_core`).
pub use access_requests_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`access_requests_inbound`).
pub use access_requests_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`access_requests_outbound`).
pub use access_requests_outbound as outbound;
