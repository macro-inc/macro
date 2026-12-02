#![deny(missing_docs)]
//! Facade over the split `channel_bots` crates, kept so imports such as
//! `channel_bots::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `channel_bots_core`: the domain: models, ports and services. No I/O.
//! - `channel_bots_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `channel_bots_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`channel_bots_core`).
pub use channel_bots_core as domain;

/// Inbound adapters for channel bot triggers.
pub use channel_bots_inbound as inbound;

/// Outbound adapters for channel bot dependencies.
pub use channel_bots_outbound as outbound;
