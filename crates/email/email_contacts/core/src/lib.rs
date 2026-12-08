#![deny(missing_docs)]
//! Part of `email_contacts`: the rules for a mailbox's contacts
//! (`email_contacts`) and the recipients its messages name
//! (`email_message_recipients`). Which addresses a message's contacts are,
//! how they are normalized, which synced contact changes count as renames,
//! and which addresses a contact list leaves out. No I/O: the statements sit
//! behind the ports in [`upsert_message`] and [`upsert_sync`].

pub mod normalize;
pub mod reads;
pub mod upsert_message;
pub mod upsert_sync;
