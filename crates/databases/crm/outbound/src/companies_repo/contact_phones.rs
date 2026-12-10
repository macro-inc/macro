//! Postgres implementation of [`ContactPhonesRepository`].

use phone_number::PhoneNumber;
use uuid::Uuid;

use super::CompaniesRepositoryImpl;
use crm_core::{
    contact_phones::{ContactPhone, ContactPhonesRepository, PhoneSource},
    model::CrmError,
};

fn storage(error: sqlx::Error) -> CrmError {
    CrmError::StorageLayerError(error.into())
}

impl ContactPhonesRepository for CompaniesRepositoryImpl {
    #[tracing::instrument(skip_all, fields(%team_id, %contact_id), err)]
    async fn contact_phones_for_viewer(
        &self,
        team_id: &Uuid,
        contact_id: &Uuid,
        include_hidden: bool,
        actor: Option<&str>,
    ) -> Result<Option<Vec<ContactPhone>>, CrmError> {
        let mut tx = self.pool.begin().await.map_err(storage)?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(tx.as_mut())
            .await
            .map_err(storage)?;
        let rows = sqlx::query!(
            r#"
            SELECT p.phone AS "phone?", p.source AS "source?"
            FROM (
                SELECT id, team_id, company_id, hidden, visibility, user_id
                FROM crm_contacts
                WHERE id = $1
                OFFSET 0
            ) ct
            LEFT JOIN crm_companies co ON co.id = ct.company_id
            LEFT JOIN crm_contact_phones p ON p.contact_id = ct.id
            WHERE ct.team_id = $2
              AND ($3 OR (ct.hidden = FALSE AND co.hidden IS NOT TRUE))
              AND (ct.visibility = 'team' OR ct.user_id = $4)
              AND (ct.company_id IS NULL OR (co.team_id = $2 AND (co.visibility = 'team' OR co.user_id = $4)))
            ORDER BY p.created_at, p.phone
            "#,
            contact_id,
            team_id,
            include_hidden,
            actor,
        )
        .fetch_all(tx.as_mut())
        .await
        .map_err(storage)?;
        tx.commit().await.map_err(storage)?;
        if rows.is_empty() {
            return Ok(None);
        }
        rows.into_iter()
            .filter_map(|row| row.phone.zip(row.source))
            .map(|(phone, source)| {
                Ok(ContactPhone {
                    phone: PhoneNumber::parse(&phone).ok_or_else(|| {
                        CrmError::StorageLayerError(anyhow::anyhow!("stored phone is not E.164"))
                    })?,
                    source: source
                        .parse::<PhoneSource>()
                        .map_err(|error| CrmError::StorageLayerError(error.into()))?,
                })
            })
            .collect::<Result<Vec<_>, CrmError>>()
            .map(Some)
    }

    #[tracing::instrument(skip_all, fields(%team_id, %contact_id, count = phones.len() as i64), err)]
    async fn set_contact_phones_for_viewer(
        &self,
        team_id: &Uuid,
        contact_id: &Uuid,
        phones: &[PhoneNumber],
        include_hidden: bool,
        actor: Option<&str>,
    ) -> Result<Option<Vec<ContactPhone>>, CrmError> {
        let mut numbers: Vec<String> = Vec::with_capacity(phones.len());
        for phone in phones {
            let text = phone.to_string();
            if !numbers.contains(&text) {
                numbers.push(text);
            }
        }
        let mut tx = self.pool.begin().await.map_err(storage)?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(tx.as_mut())
            .await
            .map_err(storage)?;
        Self::lock_email_privacy(&mut tx, *team_id, true).await?;
        // Lock the contact so concurrent edits apply one after the other.
        let visible = sqlx::query_scalar!(
            r#"
            SELECT ct.id
            FROM (
                SELECT id, team_id, company_id, hidden, visibility, user_id
                FROM crm_contacts
                WHERE id = $1
                OFFSET 0
                FOR UPDATE
            ) ct
            LEFT JOIN crm_companies co ON co.id = ct.company_id
            WHERE ct.team_id = $2
              AND ($3 OR (ct.hidden = FALSE AND co.hidden IS NOT TRUE))
              AND (ct.visibility = 'team' OR ct.user_id = $4)
              AND (ct.company_id IS NULL OR (co.team_id = $2 AND (co.visibility = 'team' OR co.user_id = $4)))
            "#,
            contact_id,
            team_id,
            include_hidden,
            actor,
        )
        .fetch_optional(tx.as_mut())
        .await
        .map_err(storage)?;
        if visible.is_none() {
            return Ok(None);
        }
        sqlx::query!(
            "DELETE FROM crm_contact_phones WHERE contact_id = $1 AND NOT (phone = ANY($2))",
            contact_id,
            &numbers,
        )
        .execute(tx.as_mut())
        .await
        .map_err(storage)?;
        // Stamp each number in the caller's order using the transaction's now()
        // so editing one in place does not move it behind older rows when reads
        // sort by (created_at, phone). Kept rows preserve their original source.
        sqlx::query!(
            r#"
            WITH base AS (
                SELECT GREATEST(
                    now(),
                    COALESCE(
                        (SELECT MAX(created_at) FROM crm_contact_phones WHERE contact_id = $1),
                        '-infinity'::timestamptz
                    )
                ) AS at
            )
            INSERT INTO crm_contact_phones (contact_id, phone, source, created_at)
            SELECT $1, item.phone, $3, (SELECT at FROM base) + item.ord * INTERVAL '1 microsecond'
            FROM UNNEST($2::text[]) WITH ORDINALITY AS item(phone, ord)
            ON CONFLICT (contact_id, phone) DO UPDATE SET created_at = EXCLUDED.created_at
            "#,
            contact_id,
            &numbers,
            PhoneSource::Manual.as_ref(),
        )
        .execute(tx.as_mut())
        .await
        .map_err(storage)?;
        sqlx::query!(
            "UPDATE crm_contacts SET manually_created = TRUE, updated_at = now() WHERE id = $1",
            contact_id
        )
        .execute(tx.as_mut())
        .await
        .map_err(storage)?;
        tx.commit().await.map_err(storage)?;
        self.contact_phones_for_viewer(team_id, contact_id, include_hidden, actor)
            .await
    }

    #[tracing::instrument(skip_all, fields(%team_id, count = phones.len() as i64), err)]
    async fn add_contact_phones_for_viewer(
        &self,
        team_id: &Uuid,
        phones: &[(Uuid, PhoneNumber)],
        source: PhoneSource,
        include_hidden: bool,
        actor: Option<&str>,
    ) -> Result<u64, CrmError> {
        if phones.is_empty() {
            return Ok(0);
        }
        let (contact_ids, numbers): (Vec<Uuid>, Vec<String>) = phones
            .iter()
            .map(|(contact_id, phone)| (*contact_id, phone.to_string()))
            .unzip();
        let mut tx = self.pool.begin().await.map_err(storage)?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(tx.as_mut())
            .await
            .map_err(storage)?;
        Self::lock_email_privacy(&mut tx, *team_id, true).await?;
        // Place appended rows after any existing rows for each contact, in
        // caller order, so rapid appends stay behind earlier entries.
        let added = sqlx::query!(
            r#"
            WITH existing AS MATERIALIZED (
                SELECT contact_id, MAX(created_at) AS max_created_at
                FROM crm_contact_phones
                WHERE contact_id = ANY($2::uuid[])
                GROUP BY contact_id
            )
            INSERT INTO crm_contact_phones (contact_id, phone, source, created_at)
            SELECT
                n.contact_id,
                n.phone,
                $4,
                GREATEST(
                    now(),
                    COALESCE(e.max_created_at, '-infinity'::timestamptz)
                ) + n.ord * INTERVAL '1 microsecond'
            FROM UNNEST($2::uuid[], $3::text[]) WITH ORDINALITY AS n(contact_id, phone, ord)
            CROSS JOIN LATERAL (
                SELECT id, team_id, company_id, hidden, visibility, user_id
                FROM crm_contacts
                WHERE id = n.contact_id
                OFFSET 0
            ) ct
            LEFT JOIN crm_companies co ON co.id = ct.company_id
            LEFT JOIN existing e ON e.contact_id = n.contact_id
            WHERE ct.team_id = $1
              AND ($5 OR (ct.hidden = FALSE AND co.hidden IS NOT TRUE))
              AND (ct.visibility = 'team' OR ct.user_id = $6)
              AND (
                  ct.company_id IS NULL
                  OR (co.team_id = $1 AND (co.visibility = 'team' OR co.user_id = $6))
              )
            ON CONFLICT (contact_id, phone) DO NOTHING
            "#,
            team_id,
            &contact_ids,
            &numbers,
            source.as_ref(),
            include_hidden,
            actor,
        )
        .execute(tx.as_mut())
        .await
        .map_err(storage)?
        .rows_affected();
        tx.commit().await.map_err(storage)?;
        Ok(added)
    }
}
