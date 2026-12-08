#![deny(missing_docs)]
//! Part of `reminders`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Outbound (driven) adapters for reminders.

#[cfg(feature = "notify")]
pub mod notification_notifier;

#[cfg(feature = "postgres")]
pub mod pg_reminders_repo;

#[cfg(feature = "dispatch-sqs")]
pub mod sqs_dispatch_queue;
