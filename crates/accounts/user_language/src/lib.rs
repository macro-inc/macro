#![deny(missing_docs)]
//! The `user_language` family: re-exports its layers as `domain`, `inbound` and
//! `outbound`. Depend on a layer crate directly when you need only one:
//! - `user_language_core`: the domain: models, ports and services. No I/O.
//! - `user_language_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `user_language_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`user_language_core`).
pub use user_language_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`user_language_inbound`).
#[cfg(feature = "inbound")]
pub use user_language_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`user_language_outbound`).
#[cfg(feature = "outbound")]
pub use user_language_outbound as outbound;
