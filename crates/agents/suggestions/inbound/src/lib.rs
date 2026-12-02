#![deny(missing_docs)]
//! Part of `suggestions`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! The HTTP routes, the consumer that resolves suggestions from events, and
//! the one that moves background runs from their sessions' lifecycle events.

pub mod kafka_consumer;
pub mod router;
pub mod run_consumer;
/// The routes' OpenAPI, merged into the spec of the service that serves them.
pub mod swagger;

// The Postgres-backed harness the family's tests share; see `tests/support`.
#[cfg(test)]
#[path = "../../tests/support/mod.rs"]
mod support;
