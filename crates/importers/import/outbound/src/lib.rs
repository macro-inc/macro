#![deny(missing_docs)]
//! Part of `import`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Outbound adapters for import persistence, notifications, and entity enrichment.

pub mod document_properties;
pub mod gateway_notifier;
pub mod import_rollout;
pub mod pg_import_repo;
pub mod slack_api_source;
pub mod source_api_access;

pub mod source_binding;

#[cfg(test)]
#[path = "../../tests/support/span_capture.rs"]
mod span_capture;
