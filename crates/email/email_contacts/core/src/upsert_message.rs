//! The contacts a message names: one per lowercased address, the first name
//! seen wins, and an existing contact keeps its id and gains a name only when
//! it has none.

#[cfg(test)]
mod test;

use crate::normalize;
use email_types::db::address::{self, FetchedAddressId};
use email_types::db::contact::ContactPhotoless;
use email_types::db::message;
use std::collections::HashMap;
use std::future::Future;
use uuid::Uuid;

/// The `email_contacts` statements a message's contacts need.
pub trait MessageContactRows: Send + Sync {
    /// The storage failure.
    type Err: std::error::Error + Send + Sync + 'static;

    /// The contacts of `link_id` among `emails` (already lowercased).
    fn fetch_contacts_by_emails(
        &self,
        link_id: Uuid,
        emails: &[String],
    ) -> impl Future<Output = Result<Vec<FetchedAddressId>, Self::Err>> + Send;

    /// Sets each contact's name where it has none.
    fn update_missing_contact_names(
        &self,
        updates: &[(Uuid, String)],
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Inserts the contacts no other writer has claimed, returning the ones
    /// this call inserted.
    fn insert_new_contacts(
        &self,
        contacts: &[ContactPhotoless],
    ) -> impl Future<Output = Result<Vec<FetchedAddressId>, Self::Err>> + Send;
}

/// Finds or creates a contact for every address in `addresses_data` and
/// returns the sender's contact id and the To, Cc and Bcc recipients.
/// An address missing after the upsert is logged and left out.
#[tracing::instrument(skip(rows, addresses_data), err)]
pub async fn parse_and_upsert_message_contacts<R: MessageContactRows>(
    rows: &R,
    link_id: Uuid,
    addresses_data: address::ParsedAddresses,
) -> Result<address::UpsertedRecipients, R::Err> {
    // ensure we don't process the same email addresses more than once
    let mut unique_addresses_map: HashMap<String, Option<String>> = HashMap::new();

    let mut all_parsed_addrs: Vec<&address::EmailAddress> = Vec::new();
    if let Some(from) = &addresses_data.from {
        all_parsed_addrs.push(from);
    }
    all_parsed_addrs.extend(addresses_data.to.iter());
    all_parsed_addrs.extend(addresses_data.cc.iter());
    all_parsed_addrs.extend(addresses_data.bcc.iter());

    for addr in all_parsed_addrs {
        unique_addresses_map
            .entry(addr.email_address.clone().to_lowercase())
            .or_insert_with(|| addr.name.clone());
    }

    let mut results = address::UpsertedRecipients::default();
    if unique_addresses_map.is_empty() {
        return Ok(results);
    }

    let addresses_to_upsert: Vec<ContactPhotoless> = unique_addresses_map
        .into_iter()
        .map(|(email_address, name)| ContactPhotoless {
            id: macro_uuid::generate_uuid_v7(),
            link_id,
            email_address,
            name,
        })
        .collect();

    let email_to_id_map = upsert_message_contacts(rows, addresses_to_upsert).await?;

    if let Some(ref from_addr) = addresses_data.from {
        let normalized_from = from_addr.email_address.to_lowercase();
        if let Some(id) = email_to_id_map.get(&normalized_from) {
            results.from_contact_id = Some(*id);
        } else {
            tracing::error!(email=%from_addr.email_address,"From ID missing post-upsert");
        }
    }

    let mut db_recipients = Vec::new();
    let recipient_groups = [
        (&addresses_data.to, address::EmailRecipientType::To),
        (&addresses_data.cc, address::EmailRecipientType::Cc),
        (&addresses_data.bcc, address::EmailRecipientType::Bcc),
    ];

    for (addr_vec, recip_type) in recipient_groups.iter() {
        for addr in *addr_vec {
            let normalized_email = addr.email_address.to_lowercase();
            if let Some(id) = email_to_id_map.get(&normalized_email) {
                db_recipients.push(message::MessageRecipient {
                    contact_id: *id,
                    recipient_type: recip_type.clone(),
                    name: addr.name.clone(),
                });
            } else {
                tracing::error!(email=%addr.email_address, type=?recip_type, "Recipient ID missing post-upsert");
            }
        }
    }
    results.recipients = db_recipients;

    Ok(results)
}

/// Resolves every contact to an id: existing rows first (filling a missing
/// name), then an insert of the rest, then a re-read of any address a
/// concurrent writer inserted first.
#[tracing::instrument(skip(rows, contacts), err)]
async fn upsert_message_contacts<R: MessageContactRows>(
    rows: &R,
    contacts: Vec<ContactPhotoless>,
) -> Result<HashMap<String, Uuid>, R::Err> {
    let contacts: Vec<_> = contacts
        .into_iter()
        .map(normalize::normalize_contact)
        .collect();

    let Some(link_id) = contacts.first().map(|contact| contact.link_id) else {
        return Ok(HashMap::new());
    };
    let emails: Vec<String> = contacts.iter().map(|c| c.email_address.clone()).collect();

    // Step 1: Fetch existing (fast, no locks)
    let existing = rows.fetch_contacts_by_emails(link_id, &emails).await?;

    let mut result_map: HashMap<String, Uuid> = existing
        .into_iter()
        .map(|r| (r.email_address, r.id))
        .collect();

    // Update names for existing contacts that don't have one yet
    let name_updates: Vec<_> = contacts
        .iter()
        .filter_map(|c| {
            c.name.as_ref().and_then(|name| {
                result_map
                    .get(&c.email_address)
                    .map(|id| (*id, name.clone()))
            })
        })
        .collect();

    if !name_updates.is_empty() {
        rows.update_missing_contact_names(&name_updates).await?;
    }

    // Step 2: Filter to contacts we don't have yet
    let new_contacts: Vec<_> = contacts
        .into_iter()
        .filter(|c| !result_map.contains_key(&c.email_address))
        .collect();

    if new_contacts.is_empty() {
        return Ok(result_map);
    }

    // Step 3: Try to insert new contacts
    let inserted = rows.insert_new_contacts(&new_contacts).await?;

    let new_emails: Vec<String> = new_contacts
        .iter()
        .map(|c| c.email_address.clone())
        .collect();

    for row in inserted {
        result_map.insert(row.email_address, row.id);
    }

    // Step 4: Any still missing? Fetch them (handles race condition)
    let still_missing: Vec<String> = new_emails
        .iter()
        .filter(|e| !result_map.contains_key(*e))
        .cloned()
        .collect();

    if !still_missing.is_empty() {
        let fetched = rows
            .fetch_contacts_by_emails(link_id, &still_missing)
            .await?;

        for row in fetched {
            result_map.insert(row.email_address, row.id);
        }
    }

    Ok(result_map)
}
