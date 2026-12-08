//! Message contacts and recipients: the statements behind
//! [`MessageContactRows`], and the recipient write a message insert runs in
//! its transaction.

#[cfg(test)]
mod test;

use crate::PgEmailContacts;
use email_contacts_core::upsert_message::{self, MessageContactRows};
use email_types::db;
use email_types::db::address;
use email_types::db::contact::ContactPhotoless;
use sqlx::PgPool;
use sqlx::types::Uuid;

/// Finds or creates the contacts `addresses_data` names on `link_id`
/// (see [`email_contacts_core::upsert_message::parse_and_upsert_message_contacts`]).
pub async fn parse_and_upsert_message_contacts(
    pool: &PgPool,
    link_id: Uuid,
    addresses_data: address::ParsedAddresses,
) -> Result<address::UpsertedRecipients, sqlx::Error> {
    upsert_message::parse_and_upsert_message_contacts(
        &PgEmailContacts::new(pool.clone()),
        link_id,
        addresses_data,
    )
    .await
}

impl MessageContactRows for PgEmailContacts {
    type Err = sqlx::Error;

    async fn fetch_contacts_by_emails(
        &self,
        link_id: Uuid,
        emails: &[String],
    ) -> Result<Vec<address::FetchedAddressId>, sqlx::Error> {
        fetch_contacts_by_emails(&self.pool, link_id, emails).await
    }

    async fn update_missing_contact_names(
        &self,
        updates: &[(Uuid, String)],
    ) -> Result<(), sqlx::Error> {
        update_missing_contact_names(&self.pool, updates).await
    }

    async fn insert_new_contacts(
        &self,
        contacts: &[ContactPhotoless],
    ) -> Result<Vec<address::FetchedAddressId>, sqlx::Error> {
        insert_new_contacts(&self.pool, contacts).await
    }
}

#[tracing::instrument(skip(pool, emails), err)]
async fn fetch_contacts_by_emails(
    pool: &PgPool,
    link_id: Uuid,
    emails: &[String],
) -> Result<Vec<address::FetchedAddressId>, sqlx::Error> {
    let results = sqlx::query_as!(
        address::FetchedAddressId,
        r#"
        SELECT id, email_address
        FROM email_contacts
        WHERE link_id = $1 AND email_address = ANY($2)
        "#,
        link_id,
        emails
    )
    .fetch_all(pool)
    .await?;

    Ok(results)
}

#[tracing::instrument(skip(pool, updates), err)]
async fn update_missing_contact_names(
    pool: &PgPool,
    updates: &[(Uuid, String)],
) -> Result<(), sqlx::Error> {
    // Rows are locked in array order; concurrent messages naming the same contacts must lock
    // them in the same order or they deadlock.
    let mut updates: Vec<&(Uuid, String)> = updates.iter().collect();
    updates.sort_unstable_by_key(|(id, _)| *id);

    let ids: Vec<Uuid> = updates.iter().map(|(id, _)| *id).collect();
    let names: Vec<String> = updates.iter().map(|(_, name)| name.clone()).collect();

    sqlx::query!(
        r#"
        UPDATE email_contacts
        SET name = data.name, updated_at = now()
        FROM (SELECT unnest($1::uuid[]) as id, unnest($2::text[]) as name) as data
        WHERE email_contacts.id = data.id
          AND email_contacts.name IS NULL
        "#,
        &ids,
        &names
    )
    .execute(pool)
    .await?;

    Ok(())
}

#[tracing::instrument(skip(pool, contacts), err)]
async fn insert_new_contacts(
    pool: &PgPool,
    contacts: &[ContactPhotoless],
) -> Result<Vec<address::FetchedAddressId>, sqlx::Error> {
    // Rows claim their (link_id, email_address) keys in array order; concurrent messages that
    // share new addresses must claim them in the same order or they deadlock.
    let mut contacts: Vec<&ContactPhotoless> = contacts.iter().collect();
    contacts
        .sort_unstable_by(|a, b| (a.link_id, &a.email_address).cmp(&(b.link_id, &b.email_address)));

    let mut ids: Vec<Uuid> = Vec::with_capacity(contacts.len());
    let mut link_ids: Vec<Uuid> = Vec::with_capacity(contacts.len());
    let mut emails: Vec<String> = Vec::with_capacity(contacts.len());
    let mut names: Vec<Option<String>> = Vec::with_capacity(contacts.len());

    for contact in contacts {
        ids.push(contact.id);
        link_ids.push(contact.link_id);
        emails.push(contact.email_address.clone());
        names.push(contact.name.clone());
    }

    let inserted = sqlx::query_as!(
        address::FetchedAddressId,
        r#"
        INSERT INTO email_contacts (id, link_id, email_address, name)
        SELECT * FROM unnest($1::uuid[], $2::uuid[], $3::text[], $4::text[])
        ON CONFLICT (link_id, email_address) DO NOTHING
        RETURNING id, email_address
        "#,
        &ids,
        &link_ids,
        &emails,
        &names as _
    )
    .fetch_all(pool)
    .await?;

    Ok(inserted)
}

/// Replaces a message's recipients with `upserted_recipients` on the
/// caller's connection, so it commits with the message.
pub async fn upsert_message_recipients(
    tx: &mut sqlx::PgConnection,
    message_id: Uuid,
    upserted_recipients: &address::UpsertedRecipients,
) -> Result<(), sqlx::Error> {
    if upserted_recipients.recipients.is_empty() {
        return Ok(());
    }

    let n = upserted_recipients.recipients.len();
    let mut contact_ids_to_insert: Vec<Uuid> = Vec::with_capacity(n);
    let mut names_to_insert: Vec<Option<String>> = Vec::with_capacity(n);
    let mut recipient_types_to_insert: Vec<address::EmailRecipientType> = Vec::with_capacity(n);

    for recipient in &upserted_recipients.recipients {
        contact_ids_to_insert.push(recipient.contact_id);
        names_to_insert.push(recipient.name.clone());
        recipient_types_to_insert.push(recipient.recipient_type.clone());
    }

    // Delete existing recipients for the message_id that don't match the values we are about to
    // insert, in case this is an upsert and some values got removed since the last insert (think
    // drafts). An unchanged set deletes and inserts nothing.
    sqlx::query!(
        r#"
        WITH incoming AS (
            SELECT * FROM unnest($2::uuid[], $3::text[], $4::email_recipient_type[])
            AS t(contact_id, name, recipient_type)
        ), removed AS (
            DELETE FROM email_message_recipients
            WHERE message_id = $1::uuid
              AND (contact_id, recipient_type) NOT IN (
                  SELECT contact_id, recipient_type FROM incoming
              )
        )
        INSERT INTO email_message_recipients (message_id, contact_id, name, recipient_type)
        SELECT $1, contact_id, name, recipient_type FROM incoming
        ON CONFLICT (message_id, contact_id, recipient_type) DO NOTHING
        "#,
        message_id,
        &contact_ids_to_insert,
        &names_to_insert as &[Option<String>],
        &recipient_types_to_insert as &[db::address::EmailRecipientType]
    )
    .execute(&mut *tx)
    .await?;

    Ok(())
}
