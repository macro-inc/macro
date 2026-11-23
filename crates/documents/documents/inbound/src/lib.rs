#![deny(missing_docs)]
//! Part of `documents`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! Inbound adapters for the documents domain.

#[cfg(feature = "axum")]
pub mod axum_router;

#[cfg(feature = "ai_tools")]
pub mod toolset;

#[cfg(feature = "attachment")]
pub mod attachment;

#[cfg(all(test, feature = "ai_tools"))]
mod test_claims;
