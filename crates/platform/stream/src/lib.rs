//! The `stream` family: re-exports its layers as `domain` and `outbound`.
//! Depend on a layer crate directly when you need only one:
//! - `stream_core`: the domain: models, ports and services. No I/O.
//! - `stream_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`stream_core`).
pub use stream_core as domain;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`stream_outbound`).
pub use stream_outbound as outbound;
