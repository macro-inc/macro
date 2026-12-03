#![deny(missing_docs)]
//! The `connection` family: re-exports its layers as `domain` and `outbound`.
//! Depend on a layer crate directly when you need only one:
//! - `connection_core`: the domain: models, ports and services, with no direct adapter I/O.
//! - `connection_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No direct adapter I/O (`connection_core`).
pub use connection_core as domain;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`connection_outbound`).
#[cfg(feature = "outbound")]
pub use connection_outbound as outbound;
