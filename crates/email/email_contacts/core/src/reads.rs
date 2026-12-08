//! What the contact reads return once the rows are read: which addresses a
//! contact list leaves out and how a thread's senders are listed.

#[cfg(test)]
mod test;

use chrono::{DateTime, Utc};
use email_utils::{dedupe_emails, is_generic_email};
use std::collections::HashMap;
use uuid::Uuid;

/// Each thread's distinct senders as `(email, name)`, oldest message first.
pub type ThreadContactsMap = HashMap<Uuid, Vec<(String, Option<String>)>>;

/// `(email, name, first_at, last_at)` for a contact's known activity
/// range on a link — what the `populate_crm_for_user` historical seed
/// turns into CRM population requests.
pub type CrmContactRange = (String, Option<String>, DateTime<Utc>, DateTime<Utc>);

/// How many times the caller's limit the top-sent read fetches, since
/// automated addresses are dropped after it.
pub const TOP_SENT_OVERFETCH: usize = 5;

/// One sender of one thread's message, in message order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThreadSender {
    /// The message's thread.
    pub thread_id: Uuid,
    /// The sender's address.
    pub email_address: String,
    /// The name the message gave, else the contact's.
    pub name: Option<String>,
}

/// Groups senders by thread, keeping the first of each `(email, name)` pair.
pub fn group_thread_senders(senders: Vec<ThreadSender>) -> ThreadContactsMap {
    let mut result: ThreadContactsMap = HashMap::new();
    for row in senders {
        let contacts = result.entry(row.thread_id).or_default();
        if !contacts
            .iter()
            .any(|(e, n)| *e == row.email_address && *n == row.name)
        {
            contacts.push((row.email_address, row.name));
        }
    }
    result
}

/// Drops automated addresses ([`is_generic_email`]).
pub fn without_generic_emails(emails: Vec<String>) -> Vec<String> {
    emails
        .into_iter()
        .filter(|email| !is_generic_email(email))
        .collect()
}

/// The rows the top-sent read fetches for a caller asking for `limit`.
pub fn top_sent_window(limit: usize) -> i64 {
    i64::try_from(limit.saturating_mul(TOP_SENT_OVERFETCH)).unwrap_or(i64::MAX)
}

/// The first `limit` non-automated addresses of a top-sent read.
pub fn top_sent_emails(emails: Vec<String>, limit: usize) -> Vec<String> {
    emails
        .into_iter()
        .filter(|email| !is_generic_email(email))
        .take(limit)
        .collect()
}

/// Sent-to addresses with `+` aliases folded ([`dedupe_emails`]) and
/// automated addresses dropped.
pub fn sent_contact_emails(emails: Vec<String>) -> Vec<String> {
    without_generic_emails(dedupe_emails(emails))
}
