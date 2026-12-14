//! What the contact reads return once the rows are read: which addresses a
//! contact list leaves out, how a thread's senders are listed, and which keys a
//! display-name lookup reads.

#[cfg(test)]
mod test;

use chrono::{DateTime, Utc};
use email_utils::is_generic_email;
use std::collections::{BTreeSet, HashMap, HashSet};
use uuid::Uuid;

/// Each thread's distinct senders as `(email, name)`, oldest message first.
pub type ThreadContactsMap = HashMap<Uuid, Vec<(String, Option<String>)>>;

/// `(email, name, first_at, last_at)` for a contact's known activity
/// range on a link — what the `populate_crm_for_user` historical seed
/// turns into CRM population requests.
pub type CrmContactRange = (String, Option<String>, DateTime<Utc>, DateTime<Utc>);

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

/// Sent-to addresses trimmed and lowercased (a plus-tagged address stays its
/// own contact), automated addresses ([`is_generic_email`]) dropped, sorted and
/// distinct.
pub fn sent_contact_emails(emails: Vec<String>) -> Vec<String> {
    let emails: BTreeSet<String> = emails
        .into_iter()
        .map(|email| email.trim().to_ascii_lowercase())
        .filter(|email| !is_generic_email(email))
        .collect();
    emails.into_iter().collect()
}

/// Upper bound on distinct lowercased addresses resolved in one display-name lookup.
pub const MAX_CONTACT_NAME_LOOKUP_EMAILS: usize = 200;

/// Upper bound on distinct inbox links resolved in one display-name lookup.
pub const MAX_CONTACT_NAME_LOOKUP_LINKS: usize = 25;

/// Hard cap on `|link_ids| * |emails|` lateral B-tree probes per lookup.
pub const MAX_CONTACT_NAME_LOOKUP_PAIRS: usize = 500;

/// One display-name entry stored in `email_contacts` for an inbox link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContactDisplayNameRow {
    /// The inbox link the contact belongs to.
    pub link_id: Uuid,
    /// The contact's address, lowercased.
    pub email: String,
    /// The contact's non-empty display name.
    pub name: String,
}

/// The links and lowercased addresses a display-name lookup reads: each
/// distinct, in the order given, capped so the lookup makes at most
/// [`MAX_CONTACT_NAME_LOOKUP_PAIRS`] probes. `None` when nothing is left to
/// look up.
pub fn contact_name_lookup_keys(
    link_ids: &[Uuid],
    emails: &[String],
) -> Option<(Vec<Uuid>, Vec<String>)> {
    if link_ids.is_empty() || emails.is_empty() {
        return None;
    }
    let mut seen_links = HashSet::with_capacity(link_ids.len());
    let unique_links: Vec<Uuid> = link_ids
        .iter()
        .copied()
        .filter(|id| seen_links.insert(*id))
        .take(MAX_CONTACT_NAME_LOOKUP_LINKS)
        .collect();
    if unique_links.is_empty() {
        return None;
    }

    let max_emails = (MAX_CONTACT_NAME_LOOKUP_PAIRS / unique_links.len())
        .clamp(1, MAX_CONTACT_NAME_LOOKUP_EMAILS);
    let mut seen_emails = HashSet::with_capacity(max_emails);
    let lower_emails: Vec<String> = emails
        .iter()
        .map(|email| email.trim().to_lowercase())
        .filter(|email| !email.is_empty() && seen_emails.insert(email.clone()))
        .take(max_emails)
        .collect();
    if lower_emails.is_empty() {
        return None;
    }
    Some((unique_links, lower_emails))
}
