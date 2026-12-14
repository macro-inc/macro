//! Contacts from the provider's contact sync (initial backfill and the daily
//! cron): which rows are stored, how their addresses are keyed, and which
//! stored contacts the sync renamed.

#[cfg(test)]
mod test;

use email_types::db;
use std::collections::HashMap;
use std::future::Future;
use uuid::Uuid;

/// Addresses this long or longer are not stored.
pub const MAX_SYNCED_EMAIL_LEN: usize = 310;

/// A stored contact as the sync found it before writing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExistingContact {
    /// The contact's id.
    pub id: Uuid,
    /// Its stored (lowercased) address.
    pub email_address: String,
    /// Its stored name.
    pub name: Option<String>,
}

/// The synced contacts to write, one entry per column, index-aligned.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SyncedContactColumns {
    /// Ids for contacts that are new.
    pub ids: Vec<Uuid>,
    /// Each contact's inbox.
    pub link_ids: Vec<Uuid>,
    /// Lowercased addresses.
    pub email_addresses: Vec<String>,
    /// Names; a missing one keeps the stored name.
    pub names: Vec<Option<String>>,
    /// Provider photo URLs; a missing one keeps the stored URL.
    pub original_photo_urls: Vec<Option<String>>,
    /// Stored photo URLs; a missing one keeps the stored URL.
    pub sfs_photo_urls: Vec<Option<String>>,
}

/// The `email_contacts` statements the contact sync needs.
pub trait SyncedContactRows: Send + Sync {
    /// The storage failure.
    type Err: std::error::Error + Send + Sync + 'static;

    /// The stored contacts matching each `(link_ids[i], email_addresses[i])`.
    fn fetch_existing_contacts(
        &self,
        link_ids: &[Uuid],
        email_addresses: &[String],
    ) -> impl Future<Output = Result<Vec<ExistingContact>, Self::Err>> + Send;

    /// Inserts each contact, or on a matching `(link_id, email_address)`
    /// overwrites the name and photo URLs the sync supplied. Returns the rows
    /// affected.
    fn upsert_synced_contacts(
        &self,
        contacts: &SyncedContactColumns,
    ) -> impl Future<Output = Result<u64, Self::Err>> + Send;
}

/// Stores `contacts` that have a usable address and returns the rows
/// affected and the ids of stored contacts whose name the sync changed.
#[tracing::instrument(skip(rows, contacts), err)]
pub async fn upsert_contacts<R: SyncedContactRows>(
    rows: &R,
    contacts: &[db::contact::Contact],
) -> Result<(u64, Vec<Uuid>), R::Err> {
    if contacts.is_empty() {
        return Ok((0, Vec::new()));
    }

    let columns = synced_contact_columns(contacts);

    if columns.link_ids.is_empty() {
        tracing::warn!("No contacts with valid email addresses to insert");
        return Ok((0, Vec::new()));
    }

    let existing_contacts = rows
        .fetch_existing_contacts(&columns.link_ids, &columns.email_addresses)
        .await?;

    let rows_affected = rows.upsert_synced_contacts(&columns).await?;

    Ok((
        rows_affected,
        renamed_contact_ids(&columns, existing_contacts),
    ))
}

/// Keeps the contacts with a non-blank address shorter than
/// [`MAX_SYNCED_EMAIL_LEN`], lowercasing it.
pub fn synced_contact_columns(contacts: &[db::contact::Contact]) -> SyncedContactColumns {
    let mut columns = SyncedContactColumns::default();

    for contact in contacts {
        if let Some(email) = &contact.email_address
            && !email.trim().is_empty()
            && email.len() < MAX_SYNCED_EMAIL_LEN
        {
            columns.ids.push(contact.id);
            columns.link_ids.push(contact.link_id);
            columns.email_addresses.push(email.to_lowercase()); // Normalize email
            columns.names.push(contact.name.clone());
            columns
                .original_photo_urls
                .push(contact.original_photo_url.clone());
            columns.sfs_photo_urls.push(contact.sfs_photo_url.clone());
        }
    }

    columns
}

/// The stored contacts whose name differs after the write: a supplied name
/// replaces the stored one, a missing name keeps it.
pub fn renamed_contact_ids(
    columns: &SyncedContactColumns,
    existing_contacts: Vec<ExistingContact>,
) -> Vec<Uuid> {
    let old_names: HashMap<String, (Uuid, Option<String>)> = existing_contacts
        .into_iter()
        .map(|row| (row.email_address, (row.id, row.name)))
        .collect();

    columns
        .email_addresses
        .iter()
        .zip(columns.names.iter())
        .filter_map(|(email, new_name)| {
            let (id, old_name) = old_names.get(email.as_str())?;
            // Mirror the COALESCE(EXCLUDED.name, email_contacts.name) logic
            let effective_new: Option<&String> = new_name.as_ref().or(old_name.as_ref());
            if effective_new != old_name.as_ref() {
                Some(*id)
            } else {
                None
            }
        })
        .collect()
}
