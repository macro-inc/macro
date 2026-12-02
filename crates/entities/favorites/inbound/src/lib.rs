#![deny(missing_docs)]
//! Part of `favorites`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! Inbound (driving) adapters for favorites.

#[cfg(feature = "inbound")]
pub mod axum_router;
#[cfg(feature = "ai_tools")]
pub mod toolset;
