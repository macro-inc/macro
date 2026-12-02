//! Part of `email`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

#[cfg(feature = "attachment")]
pub mod attachment;

#[cfg(feature = "axum")]
pub mod axum;

#[cfg(feature = "ai_tools")]
pub mod toolset;
