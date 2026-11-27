//! Facade over the split `granola_sync` crates, kept so imports such as
//! `granola_sync::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `granola_sync_core`: the domain: models, ports and services. No I/O.
//! - `granola_sync_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `granola_sync_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`granola_sync_core`).
pub use granola_sync_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`granola_sync_inbound`).
pub use granola_sync_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`granola_sync_outbound`).
pub use granola_sync_outbound as outbound;
