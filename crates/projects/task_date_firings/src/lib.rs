#![deny(missing_docs)]
//! Facade over the split `task_date_firings` crates, kept so imports such as
//! `task_date_firings::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `task_date_firings_core`: the domain: models, ports and services. No I/O.
//! - `task_date_firings_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `task_date_firings_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`task_date_firings_core`).
pub use task_date_firings_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`task_date_firings_inbound`).
pub use task_date_firings_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`task_date_firings_outbound`).
pub use task_date_firings_outbound as outbound;
