#![deny(missing_docs)]
//! Part of `import`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! Inbound adapters: the HTTP router.

pub mod axum_router;

#[cfg(test)]
#[path = "../../tests/support/span_capture.rs"]
mod span_capture;
