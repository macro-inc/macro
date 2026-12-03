#![deny(missing_docs)]
//! The `task_templates` family: re-exports its layers as `domain` and
//! `outbound`. Depend on a layer crate directly when you need only one:
//! - `task_templates_core`: the domain: models, ports and services. No I/O.
//! - `task_templates_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`task_templates_core`).
pub use task_templates_core as domain;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`task_templates_outbound`).
pub use task_templates_outbound as outbound;
