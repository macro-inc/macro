#![deny(missing_docs)]
//! The `favorites` family: re-exports its layers as `domain`, `inbound` and
//! `outbound`. Depend on a layer crate directly when you need only one:
//! - `favorites_core`: the domain: models, ports and services. No I/O.
//! - `favorites_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `favorites_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`favorites_core`).
pub use favorites_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`favorites_inbound`).
#[cfg(any(feature = "inbound", feature = "ai_tools"))]
pub use favorites_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`favorites_outbound`).
#[cfg(feature = "outbound")]
pub use favorites_outbound as outbound;
