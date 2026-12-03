#![deny(missing_docs)]
//! Part of `crm`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! Inbound adapters for the CRM domain.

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

/// Removing what one mailbox alone added, and the CRM Trash.
#[cfg(feature = "axum")]
pub mod mailbox_removal;
