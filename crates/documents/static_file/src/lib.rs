#![deny(missing_docs)]
//! Facade over the split `static_file` crates, kept so imports such as
//! `static_file::domain::...` keep working. New code should depend on the layer it
//! needs:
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
