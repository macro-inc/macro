#![deny(missing_docs)]
//! Facade over the split `referral` crates, kept so imports such as
//! `referral::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `referral_core`: the domain: models, ports and services. No I/O.
//! - `referral_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `referral_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`referral_core`).
pub use referral_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`referral_inbound`).
#[cfg(feature = "inbound")]
pub use referral_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`referral_outbound`).
#[cfg(feature = "outbound")]
pub use referral_outbound as outbound;
