#![deny(missing_docs)]
//! Facade over the split `gtm_invite` crates, kept so imports such as
//! `gtm_invite::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `gtm_invite_core`: the domain: models, ports and services. No I/O.
//! - `gtm_invite_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `gtm_invite_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`gtm_invite_core`).
pub use gtm_invite_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`gtm_invite_inbound`).
#[cfg(feature = "inbound")]
pub use gtm_invite_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`gtm_invite_outbound`).
#[cfg(feature = "outbound")]
pub use gtm_invite_outbound as outbound;
