//! Email threads: the attachment kinds a thread is flagged and filtered by,
//! the thread-level conditions search applies, and the thread sets and
//! sender mail search reads a window at a time. `email_threads_outbound`
//! holds the `email_threads` statements, on a pool or on a connection the
//! caller owns.

#![deny(missing_docs)]

/// Attachment kinds and the attachment flag backfill's outcomes.
pub mod attachments;
/// Thread-level search conditions.
pub mod search;
/// One sender's received mail.
pub mod sender_mail;
/// Thread sets read a window at a time.
pub mod windows;
