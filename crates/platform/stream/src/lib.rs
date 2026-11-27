//! Facade over the split `stream` crates, kept so imports such as
//! `stream::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `stream_core`: the domain: models, ports and services. No I/O.
//! - `stream_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`stream_core`).
pub use stream_core as domain;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`stream_outbound`).
pub use stream_outbound as outbound;
