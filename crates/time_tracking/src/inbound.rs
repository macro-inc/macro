//! Driving adapters: the HTTP routers, the AI tools, and the consumer that
//! releases a closed task's planned sessions.

pub mod axum_router;
pub mod report_router;

#[cfg(feature = "consumer")]
pub mod task_close_consumer;

#[cfg(feature = "toolset")]
pub mod toolset;
