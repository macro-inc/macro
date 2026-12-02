#![deny(missing_docs)]
//! Facade over the split `task_templates` crates, kept so imports such as
//! `task_templates::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `task_templates_core`: the domain: models, ports and services. No I/O.
//! - `task_templates_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`task_templates_core`).
pub use task_templates_core as domain;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`task_templates_outbound`).
pub use task_templates_outbound as outbound;
