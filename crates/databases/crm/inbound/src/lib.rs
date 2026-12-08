#![deny(missing_docs)]
//! Part of `crm`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! Inbound adapters for the CRM domain.

pub mod axum_extractors;
pub mod axum_router;
#[cfg(feature = "call_link")]
pub mod call_archived;
#[cfg(feature = "ai_tools")]
pub mod toolset;

/// Pipeline routes.
pub mod pipelines;

/// Pipeline entry, field and CSV routes addressed by name.
pub mod pipeline_workflows;

/// Merge review and commit routes.
pub mod record_merge;

/// Removing what one mailbox alone added, and the CRM Trash.
pub mod mailbox_removal;

/// Company logo requests shared by HTTP and agent tools.
pub mod company_logo;
