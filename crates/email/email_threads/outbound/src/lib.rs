//! Postgres statements on `email_threads`: thread rows and their provider
//! identity, the denormalized thread state recomputed from the thread's
//! messages, and the thread reads search and the sync jobs need. Statements
//! that take a `&mut PgConnection` run on the caller's connection or
//! transaction, so they commit with the caller's other writes.

#![deny(missing_docs)]

/// Empty-thread checks and deletes.
pub mod delete;
/// Thread reads on a pool.
pub mod get;
/// Whether an index a read walks is ready.
pub mod indexes;
/// Thread row inserts.
pub mod insert;
/// Provider thread locks and the moves that merge a thread into its
/// canonical copy.
pub mod provider_identity;
/// Thread lookups behind search's thread-level filters.
pub mod search_filters;
/// One sender's mail, for search.
pub mod sender_mail;
/// Thread sets read a window at a time, for search.
pub mod set_windows;
/// Denormalized thread state: metadata, signal and attachment flags.
pub mod update;
