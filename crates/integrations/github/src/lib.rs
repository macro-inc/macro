#![deny(missing_docs)]
//! Facade over the split `github` crates, kept so imports such as
//! `github::domain::...` keep working. New code should depend on the layer it
//! needs:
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
