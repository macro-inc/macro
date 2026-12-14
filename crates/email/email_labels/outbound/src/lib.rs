//! Postgres adapters for the email label ports: the label catalog
//! (`email_labels`), message labels (`email_message_labels`, read through the
//! `email_effective_message_labels` overlay) and staged Gmail label writes
//! (`email_gmail_pending_label_writes`).

#![deny(missing_docs)]

mod delete;
mod get;
mod insert;
mod pending_writes;
mod pg;
mod thread_gain;

pub use pg::{PgLabelCatalog, PgLabelState};
