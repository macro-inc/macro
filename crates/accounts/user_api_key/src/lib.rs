#![deny(missing_docs)]
//! The `user_api_key` family: re-exports its layers as `domain`, `inbound` and
//! `outbound`. Depend on a layer crate directly when you need only one:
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
