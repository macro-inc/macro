//! Postgres statements on `email_messages` and the rows written with them:
//! provider message ingestion, message reads, flag and delivery updates,
//! scheduled sends and retained deletions. Statements that take a
//! `&mut PgConnection` run on the caller's connection or transaction, so they
//! commit with the caller's other writes.

#![deny(missing_docs)]

/// Retained message deletion statements.
pub mod delete;
/// Message reads by id, provider id, thread and inbox.
pub mod get;
/// Parsed message reads for thread views.
pub mod get_parsed;
/// Parsed message reads for the search index.
pub mod get_parsed_search;
/// Message reads without bodies.
pub mod get_simple_messages;
/// Writing a provider thread and its messages.
pub mod ingest;
/// Inserting provider messages with their contacts, labels and attachments.
pub mod insert;
/// Linking replies to the messages they answer.
pub mod replying_to_id;
/// Scheduled sends.
pub mod scheduled;
/// Sent messages' provider identity.
pub mod sent_identity;
#[cfg(test)]
mod test;
/// Message flag and delivery updates.
pub mod update;
