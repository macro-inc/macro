#![deny(missing_docs)]
//! Part of `access_requests`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! HTTP transport and background delivery driver.

pub mod axum_router;
pub mod dispatch;
