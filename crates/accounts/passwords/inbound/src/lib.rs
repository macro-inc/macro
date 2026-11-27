#![deny(missing_docs)]
//! Part of `passwords`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! Authenticated HTTP transport.

pub mod agent_router;
pub mod router;

/// Bounded human-only import endpoint.
pub mod import;

#[cfg(test)]
#[path = "../../tests/support/mod.rs"]
#[expect(
    dead_code,
    reason = "Shared domain fixtures expose modes used by other layer suites"
)]
mod test_support;
