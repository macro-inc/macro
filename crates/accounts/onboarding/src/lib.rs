#![deny(missing_docs)]
//! Facade over the split `onboarding` crates, kept so imports such as
//! `onboarding::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `onboarding_core`: the domain: models, ports and services. No I/O.
//! - `onboarding_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `onboarding_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`onboarding_core`).
pub use onboarding_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`onboarding_inbound`).
pub use onboarding_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`onboarding_outbound`).
pub use onboarding_outbound as outbound;
