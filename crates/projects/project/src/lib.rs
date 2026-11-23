#![deny(missing_docs)]
//! Facade over the split `project` crates, kept so imports such as
//! `project::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `project_core`: the domain: models, ports and services. No I/O.
//! - `project_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `project_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`project_core`).
pub use project_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`project_inbound`).
#[cfg(feature = "inbound")]
pub use project_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`project_outbound`).
#[cfg(feature = "outbound")]
pub use project_outbound as outbound;
