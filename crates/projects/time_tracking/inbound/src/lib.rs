#![deny(missing_docs)]
//! Part of `time_tracking`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! Driving adapters: the HTTP routers, the AI tools, and the consumer that
//! releases a closed task's planned sessions.

pub mod axum_router;
pub mod report_router;
#[cfg(feature = "consumer")]
pub mod task_close_consumer;
#[cfg(test)]
mod test_support;

#[cfg(feature = "toolset")]
pub mod toolset;
