#![deny(missing_docs)]
//! Part of `system_properties`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Outbound adapters for system properties.
//!
//! Contains implementations of port traits.

pub mod pgpool;

/// The Time logged total on a task, written inside the time tracking repository's transactions.
pub mod time_logged;

// Retain SQLx diagnostics in the adapter error reported to the core.
fn map_sqlx_error(e: sqlx::Error) -> system_properties_core::model::SystemPropertyError {
    system_properties_core::model::SystemPropertyError::Database(
        rootcause::report!(e).into_dynamic(),
    )
}
