#![deny(missing_docs)]
//! The `dictation` family: re-exports its layers as `domain`, `inbound` and
//! `outbound`. Depend on a layer crate directly when you need only one:
//! - `dictation_core`: the domain: models, ports and services. No I/O.
//! - `dictation_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `dictation_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`dictation_core`).
pub use dictation_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`dictation_inbound`).
#[cfg(feature = "inbound")]
pub use dictation_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`dictation_outbound`).
#[cfg(feature = "outbound")]
pub use dictation_outbound as outbound;
