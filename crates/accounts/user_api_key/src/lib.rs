#![deny(missing_docs)]
//! Facade over the split `user_api_key` crates, kept so imports such as
//! `user_api_key::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `user_api_key_core`: the domain: models, ports and services. No I/O.
//! - `user_api_key_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `user_api_key_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`user_api_key_core`).
pub use user_api_key_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`user_api_key_inbound`).
#[cfg(feature = "inbound")]
pub use user_api_key_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`user_api_key_outbound`).
#[cfg(feature = "outbound")]
pub use user_api_key_outbound as outbound;
