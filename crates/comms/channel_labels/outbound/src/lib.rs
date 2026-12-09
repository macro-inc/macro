#![deny(missing_docs)]
//! Part of `channel_labels`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Driven adapters for channel labels.

#[cfg(feature = "postgres")]
pub mod pg_channel_labels_repo;
#[cfg(feature = "notification_sections")]
pub mod section_membership;
