#![deny(missing_docs)]
//! Part of `suggestion_generation`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! The generation routes.

pub mod router;
/// The routes' OpenAPI, merged into the spec of the service that serves them.
pub mod swagger;
