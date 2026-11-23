#![deny(missing_docs)]
//! Facade over the split `connection` crates, kept so imports such as
//! `connection::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `connection_core`: the domain: models, ports and services, with no direct adapter I/O.
//! - `connection_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No direct adapter I/O (`connection_core`).
pub use connection_core as domain;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`connection_outbound`).
#[cfg(feature = "outbound")]
pub use connection_outbound as outbound;
