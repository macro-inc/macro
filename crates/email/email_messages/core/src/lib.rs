//! Email messages: the types callers page a thread's messages with.
//! `email_messages_outbound` holds the `email_messages` statements: message
//! ingestion, reads, flag and delivery updates, scheduled sends and their
//! deletion bookkeeping.

#![deny(missing_docs)]

/// Paging through a thread's messages newest first.
pub mod pages;
