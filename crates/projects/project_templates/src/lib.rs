#![deny(missing_docs)]
//! Facade over the split `project_templates` crates, kept so imports such as
//! `project_templates::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `project_templates_core`: the domain: models, ports and services. No I/O.
//! - `project_templates_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`project_templates_core`).
pub use project_templates_core as domain;
pub use project_templates_core::{application, capture};

/// The outbound adapters behind the core's ports: storage, queues and external clients (`project_templates_outbound`).
pub use project_templates_outbound as outbound;
