#![deny(missing_docs)]
//! The `github` family: re-exports its layers as `domain`, `inbound` and
//! `outbound`. Depend on a layer crate directly when you need only one:
//! - `github_core`: the domain: models, ports and services. No I/O.
//! - `github_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `github_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`github_core`).
pub use github_core as domain;

pub use github_core::broker;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`github_outbound`).
#[cfg(any(
    feature = "outbound",
    feature = "sync",
    feature = "installation_claims"
))]
pub use github_outbound as outbound;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`github_inbound`).
#[cfg(feature = "inbound")]
pub use github_inbound as inbound;
