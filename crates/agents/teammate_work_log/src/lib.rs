#![deny(missing_docs)]
//! Facade over the split `teammate_work_log` crates, kept so imports such as
//! `teammate_work_log::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `teammate_work_log_core`: the domain: models, ports and services. No I/O.
//! - `teammate_work_log_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`teammate_work_log_core`).
pub use teammate_work_log_core as domain;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`teammate_work_log_outbound`).
#[cfg(feature = "outbound")]
pub use teammate_work_log_outbound as outbound;
