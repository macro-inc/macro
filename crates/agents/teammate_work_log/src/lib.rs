#![deny(missing_docs)]
//! The `teammate_work_log` family: re-exports its layers as `domain` and
//! `outbound`. Depend on a layer crate directly when you need only one:
//! - `teammate_work_log_core`: the domain: models, ports and services. No I/O.
//! - `teammate_work_log_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`teammate_work_log_core`).
pub use teammate_work_log_core as domain;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`teammate_work_log_outbound`).
#[cfg(feature = "outbound")]
pub use teammate_work_log_outbound as outbound;
