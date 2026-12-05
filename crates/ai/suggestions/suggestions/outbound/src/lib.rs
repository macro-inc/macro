#![deny(missing_docs)]
//! Part of `suggestions`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Storage, the access check, the person's drafts and who their replies wait on.

pub mod email_drafts;
pub mod pg_suggestion_repo;
pub mod reply_waits;
pub mod suggestion_access;
