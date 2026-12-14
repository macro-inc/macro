//! Postgres behind the `email_links_core` ports: `email_links`,
//! `email_links_history` and `email_gmail_histories`.
//!
//! [`PgEmailLinks`] implements every port over a pool. Writes that must
//! commit with the caller's own statements take the caller's transaction:
//! [`upsert_link`], [`upsert_gmail_history`] and [`delete_marked_link`].
#![deny(missing_docs)]

mod error;
mod histories;
mod link_history;
mod pg_email_links;
mod reads;
mod types;
mod upsert;
mod writes;

pub use error::EmailLinksError;
pub use histories::upsert_gmail_history;
pub use pg_email_links::PgEmailLinks;
pub use upsert::upsert_link;
pub use writes::delete_marked_link;
