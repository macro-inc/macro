#![deny(missing_docs)]
//! Part of `time_tracking`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! Driving adapters: the HTTP routers and the AI tools.

pub mod axum_router;
pub mod report_router;
#[cfg(test)]
mod test_support;

#[cfg(feature = "toolset")]
pub mod toolset;
