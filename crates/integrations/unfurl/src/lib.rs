#![deny(missing_docs)]
//! The `unfurl` family: re-exports its layers as `domain`, `inbound` and
//! `outbound`. Depend on a layer crate directly when you need only one:
//! - `unfurl_core`: the domain: models, ports and services. No I/O.
//! - `unfurl_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `unfurl_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`unfurl_core`).
pub use unfurl_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`unfurl_inbound`).
#[cfg(feature = "inbound")]
pub use unfurl_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`unfurl_outbound`).
#[cfg(feature = "outbound")]
pub use unfurl_outbound as outbound;
