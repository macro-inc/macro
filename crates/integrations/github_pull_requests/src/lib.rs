#![deny(missing_docs)]
//! The `github_pull_requests` family: re-exports its layers as `domain`,
//! `inbound` and `outbound`. Depend on a layer crate directly when you need
//! only one:
//! - `github_pull_requests_core`: the domain: models, ports and services. No I/O.
//! - `github_pull_requests_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `github_pull_requests_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// Broker envelopes and the generic publisher over the core broker port.
pub use github_pull_requests_core::broker;

/// The domain: models, ports and services. No I/O (`github_pull_requests_core`).
pub use github_pull_requests_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`github_pull_requests_inbound`).
#[cfg(feature = "inbound")]
pub use github_pull_requests_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`github_pull_requests_outbound`).
#[cfg(feature = "outbound")]
pub use github_pull_requests_outbound as outbound;
