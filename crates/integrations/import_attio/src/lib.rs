#![deny(missing_docs)]
//! The `import_attio` family: re-exports its layers as `domain` and `outbound`.
//! Depend on a layer crate directly when you need only one:
//! - `import_attio_core`: the domain: models, ports and services. No I/O.
//! - `import_attio_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The workspace's typed records and the read port.
pub use import_attio_core as domain;

/// The fixed REST reads through a user's connected Attio.
pub use import_attio_outbound as outbound;

/// A labelled stand-in workspace of synthetic records (feature `standin`).
#[cfg(feature = "standin")]
pub use import_attio_outbound::standin;
