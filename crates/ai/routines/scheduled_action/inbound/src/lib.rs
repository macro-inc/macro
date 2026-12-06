//! Part of `scheduled_action`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

pub mod axum_router;
pub mod draft_job_router;
pub mod draft_router;
pub mod event_run_worker;
pub mod kafka_consumer;
pub mod suggestion_router;
pub mod task_dates;
pub mod template_router;

pub mod swagger;
pub mod usage_router;
