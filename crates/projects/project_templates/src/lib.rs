#![deny(missing_docs)]
//! The `project_templates` family: re-exports its layers as `domain` and
//! `outbound`. Depend on a layer crate directly when you need only one:
//! - `project_templates_core`: the domain: models, ports and services. No I/O.
//! - `project_templates_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`project_templates_core`).
pub use project_templates_core as domain;
pub use project_templates_core::{application, capture};

/// The outbound adapters behind the core's ports: storage, queues and external clients (`project_templates_outbound`).
pub use project_templates_outbound as outbound;
