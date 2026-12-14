//! Contact-sync statements behind [`SyncedContactRows`].

#[cfg(test)]
mod test;

use crate::PgEmailContacts;
use email_contacts_core::upsert_sync::{
    self, ExistingContact, SyncedContactColumns, SyncedContactRows,
};
use email_types::db;
use sqlx::PgPool;
use sqlx::types::Uuid;

/// Upsert methods used by contact sync process, triggered by initial backfill and daily cron.
/// Upserts multiple contacts into the contacts table.
/// Returns (rows_affected, contact_ids_with_name_changes).
/// Callers map provider contacts to rows first, which clamps names to the column.
pub async fn upsert_contacts(
    pool: &PgPool,
    contacts: &[db::contact::Contact],
) -> Result<(u64, Vec<Uuid>), sqlx::Error> {
    upsert_sync::upsert_contacts(&PgEmailContacts::new(pool.clone()), contacts).await
}

impl SyncedContactRows for PgEmailContacts {
    type Err = sqlx::Error;

    async fn fetch_existing_contacts(
        &self,
        link_ids: &[Uuid],
        email_addresses: &[String],
    ) -> Result<Vec<ExistingContact>, sqlx::Error> {
        let existing_contacts = sqlx::query!(
            r#"
        SELECT id, email_address, name
        FROM email_contacts
        WHERE (link_id, email_address) IN (
            SELECT * FROM UNNEST($1::uuid[], $2::varchar[])
        )
        "#,
            link_ids,
            email_addresses
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(existing_contacts
            .into_iter()
            .map(|row| ExistingContact {
                id: row.id,
                email_address: row.email_address,
                name: row.name,
            })
            .collect())
    }

    async fn upsert_synced_contacts(
        &self,
        contacts: &SyncedContactColumns,
    ) -> Result<u64, sqlx::Error> {
        let result = sqlx::query!(
    r#"
    INSERT INTO email_contacts (id, link_id, email_address, name, original_photo_url, sfs_photo_url, updated_at)
    SELECT * FROM UNNEST($1::uuid[], $2::uuid[], $3::varchar[], $4::varchar[], $5::text[], $6::text[]), NOW()
    ON CONFLICT (link_id, email_address)
    DO UPDATE SET
        -- Overwrite existing name - contact names take precedence over names included with emails
        name = COALESCE(EXCLUDED.name, email_contacts.name),
        original_photo_url = COALESCE(EXCLUDED.original_photo_url, email_contacts.original_photo_url),
        sfs_photo_url = COALESCE(EXCLUDED.sfs_photo_url, email_contacts.sfs_photo_url),
        updated_at = NOW()
    "#,
    &contacts.ids,
    &contacts.link_ids,
    &contacts.email_addresses,
    &contacts.names as &[Option<String>],
    &contacts.original_photo_urls as &[Option<String>],
    &contacts.sfs_photo_urls as &[Option<String>]
)
.execute(&self.pool)
.await?;

        Ok(result.rows_affected())
    }
}
