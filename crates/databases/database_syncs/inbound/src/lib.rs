#![deny(missing_docs)]
//! Part of `database_syncs`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! Driving adapters: the Axum syncs router, the worker that runs due syncs,
//! and the call import's hook that marks Granola syncs due.

pub mod axum_router;
pub mod call_imports;
pub mod worker;
