#![deny(missing_docs)]
//! Part of `email_contacts`: the Postgres statements behind
//! `email_contacts_core`'s ports, and the `email_contacts` and
//! `email_message_recipients` reads and writes other email adapters run on
//! their own connection or transaction.

use sqlx::PgPool;

pub mod get;
pub mod upsert_message;
pub mod upsert_sync;

/// `email_contacts` in MacroDB, for the ports in `email_contacts_core`.
#[derive(Clone)]
pub struct PgEmailContacts {
    pool: PgPool,
}

impl PgEmailContacts {
    /// Reads and writes through `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}
