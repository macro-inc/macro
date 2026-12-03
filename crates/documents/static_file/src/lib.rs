#![deny(missing_docs)]
//! The `static_file` family: re-exports its layers as `domain`, `inbound` and
//! `outbound`. Depend on a layer crate directly when you need only one:
//! - `static_file_core`: the domain: models, ports and services. No I/O.
//! - `static_file_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `static_file_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`static_file_core`).
pub use static_file_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`static_file_inbound`).
#[cfg(feature = "attachment")]
pub use static_file_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`static_file_outbound`).
#[cfg(feature = "outbound")]
pub use static_file_outbound as outbound;
