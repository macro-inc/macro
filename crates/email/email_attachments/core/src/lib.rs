//! Email attachments: which attachments Macro imports as documents or media,
//! and the senders whose attachments it always imports. The same lists build
//! the SQL predicates `email_attachments_outbound`'s claiming queries embed,
//! so the Rust and SQL classifications cannot drift. `email_attachments_outbound`
//! holds the `email_attachments` statements.

#![deny(missing_docs)]

/// Document and media classification and the whitelisted sender domains.
pub mod filters;
