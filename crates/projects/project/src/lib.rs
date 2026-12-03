#![deny(missing_docs)]
//! The `project` family: re-exports its layers as `domain`, `inbound` and
//! `outbound`. Depend on a layer crate directly when you need only one:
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
