#![deny(missing_docs)]
//! The `hosted_runtimes` family: re-exports its layers as `domain`, `inbound`
//! and `outbound`. Depend on a layer crate directly when you need only one:
//! - `hosted_runtimes_core`: the domain: models, ports and services. No I/O.
//! - `hosted_runtimes_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `hosted_runtimes_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`hosted_runtimes_core`).
pub use hosted_runtimes_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`hosted_runtimes_inbound`).
#[cfg(feature = "inbound")]
pub use hosted_runtimes_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`hosted_runtimes_outbound`).
#[cfg(feature = "outbound")]
pub use hosted_runtimes_outbound as outbound;
