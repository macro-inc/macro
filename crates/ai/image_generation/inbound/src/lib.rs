#![deny(missing_docs)]
//! Part of `image_generation`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! Inbound adapters for image generation.

#[cfg(feature = "axum")]
pub mod axum_router;
pub mod toolset;
