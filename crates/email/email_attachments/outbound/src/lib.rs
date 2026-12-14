//! Postgres statements on `email_attachments` and the rows beside it: provider
//! attachments and their upload claims, draft and forwarded attachments, and
//! their SFS mappings. Statements that take a `&mut PgConnection` run on the
//! caller's connection or transaction, so they commit with the caller's other
//! writes.

#![deny(missing_docs)]

/// Draft attachments a user uploaded.
pub mod draft;
/// Attachments a draft forwards from another message.
pub mod forwarded;
/// Provider attachments: inserts, reads, and document links.
pub mod provider;
/// SFS mappings for attachments.
pub mod sfs;

mod mutation;
