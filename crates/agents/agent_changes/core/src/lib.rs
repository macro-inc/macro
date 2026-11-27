#![deny(missing_docs)]
//! Review changes from the GitHub pull request linked to an agent session.
//!
//! The domain service reads the PR through a port, derives per-file facts,
//! stores the patch in S3 and the summary in Postgres, and notifies viewers.
//! Capture runs after each turn and on demand, regardless of the runtime.
//! HTTP handlers pass session access receipts to the domain service. GitHub
//! repository access is checked by the owning GitHub token service.
//!
//! The changes domain: models, patch reading, ports, and the service.

pub mod error;
pub mod model;
pub mod patch;
pub mod ports;
/// Linked pull request extraction.
pub mod pull_request;
pub mod service;

/// In-memory port implementations for tests.
#[cfg(any(test, feature = "test-utils"))]
pub mod testing;
