#![deny(missing_docs)]
//! Facade over the split `account_manager` crates, kept so imports such as
//! `account_manager::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `account_manager_core`: the domain: models, ports and services. No I/O.
//! - `account_manager_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `account_manager_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`account_manager_core`).
pub use account_manager_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`account_manager_inbound`).
#[cfg(feature = "inbound")]
pub use account_manager_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`account_manager_outbound`).
#[cfg(any(feature = "outbound", feature = "postgres"))]
pub use account_manager_outbound as outbound;
