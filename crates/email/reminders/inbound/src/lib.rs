#![deny(missing_docs)]
//! Part of `reminders`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! Inbound (driving) adapters for reminders.

#[cfg(feature = "inbound")]
pub mod axum_router;

#[cfg(feature = "dispatch")]
pub mod dispatch_worker;
