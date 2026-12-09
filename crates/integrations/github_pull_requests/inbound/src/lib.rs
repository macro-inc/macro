#![deny(missing_docs)]
//! Part of `github_pull_requests`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! Inbound adapters for GitHub pull request APIs.

pub mod axum_router;
pub mod changes_router;
pub mod images_router;
