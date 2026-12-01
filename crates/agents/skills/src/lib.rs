#![deny(missing_docs)]
//! Facade over the split `skills` crates, kept so imports such as
//! `skills::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `skills_core`: the domain: models, ports and services. No I/O.
//! - `skills_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `skills_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`skills_core`).
pub use skills_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`skills_inbound`).
#[cfg(any(feature = "ai_tools", feature = "axum"))]
pub use skills_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`skills_outbound`).
#[cfg(feature = "outbound")]
pub use skills_outbound as outbound;
