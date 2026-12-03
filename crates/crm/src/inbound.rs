//! Inbound adapters for the CRM domain.

/// Calendar topic consumer for source-certified shared meeting activity.
#[cfg(feature = "calendar_activity")]
pub mod calendar_activity;

#[cfg(feature = "axum")]
pub mod axum_extractors;
#[cfg(feature = "axum")]
pub mod axum_router;
#[cfg(feature = "call_link")]
pub mod call_archived;
#[cfg(feature = "ai_tools")]
pub mod toolset;

/// Pipeline routes.
#[cfg(feature = "axum")]
pub mod pipelines;

/// Pipeline entry, field and CSV routes addressed by name.
#[cfg(feature = "axum")]
pub mod pipeline_workflows;

/// Merge review and commit routes.
#[cfg(feature = "axum")]
pub mod record_merge;
