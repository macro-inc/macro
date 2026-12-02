#![deny(missing_docs)]
//! Part of `calendar_scheduling`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! Inbound scheduling adapters.

#[cfg(feature = "inbound")]
pub mod router;
#[cfg(feature = "ai_tools")]
pub mod toolset;
