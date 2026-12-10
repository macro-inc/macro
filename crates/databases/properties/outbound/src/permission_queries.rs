//! Permission-related query helpers.
//!
//! These queries read tables owned by other domains but are needed by the
//! permission outbound adapter. They are inlined here so this crate does not
//! depend on the monolithic db client crates.

use properties_types::EntityType;
use sqlx::{Pool, Postgres};
use uuid::Uuid;

#[cfg(test)]
mod test;

/// Gets the entity's owner and whether it's deleted.
/// Errors if the entity doesn't exist or the entity type is unsupported.
pub async fn get_owner_and_deleted(
    pool: &Pool<Postgres>,
    entity_id: &str,
    entity_type: EntityType,
) -> anyhow::Result<(String, bool)> {
    let result = match entity_type {
        // The following entity types are either deleted immediately or simply
        // unsupported by this owner lookup. Calls resolve access through their
        // owning channel (see `access_entity_type`), so the caller skips this
        // path for them entirely.
        EntityType::CallRecord
        | EntityType::Initiative
        | EntityType::Channel
        | EntityType::Company
        | EntityType::Contact
        | EntityType::User
        | EntityType::Thread => {
            anyhow::bail!("unsupported entity type")
        }
        EntityType::Document | EntityType::Task => {
            sqlx::query!(
                r#"SELECT owner, "deletedAt" as deleted_at FROM "Document" WHERE id=$1"#,
                entity_id
            )
            .map(|r| (r.owner, r.deleted_at.is_some()))
            .fetch_one(pool)
            .await?
        }
        EntityType::CalendarEvent => {
            let row = sqlx::query!(
                "SELECT owner_id FROM calendar_events WHERE id = $1",
                Uuid::parse_str(entity_id)?,
            )
            .fetch_one(pool)
            .await?;
            (row.owner_id, false)
        }
        EntityType::Chat => {
            sqlx::query!(
                r#"SELECT "userId" as user_id, "deletedAt" as deleted_at FROM "Chat" WHERE id=$1"#,
                entity_id
            )
            .map(|r| (r.user_id, r.deleted_at.is_some()))
            .fetch_one(pool)
            .await?
        }
        EntityType::Project => sqlx::query!(
            r#"SELECT "userId" as user_id, "deletedAt" as deleted_at FROM "Project" WHERE id=$1"#,
            entity_id
        )
        .map(|r| (r.user_id, r.deleted_at.is_some()))
        .fetch_one(pool)
        .await?,
        // A row has no owner or trash state of its own: both are its
        // database's.
        EntityType::DatabaseRow => {
            sqlx::query!(
                r#"
            SELECT d.user_id AS owner_id, d.trashed_at
            FROM database_rows r
            JOIN database_tables t ON t.id = r.table_id
            JOIN database_entities d ON d.database_id = t.database_id
            WHERE r.id = $1
            "#,
                Uuid::parse_str(entity_id)?,
            )
            .map(|r| (r.owner_id, r.trashed_at.is_some()))
            .fetch_one(pool)
            .await?
        }
    };

    Ok(result)
}

/// Gets the macro user id of the owner of an email thread via its link.
/// Returns `None` if the thread doesn't exist.
pub async fn get_macro_id_from_thread_id(
    pool: &Pool<Postgres>,
    thread_id: Uuid,
) -> anyhow::Result<Option<String>> {
    let macro_id = sqlx::query_scalar!(
        r#"
        SELECT l.macro_id
        FROM email_threads t
        JOIN email_links l ON t.link_id = l.id
        WHERE t.id = $1
        "#,
        thread_id
    )
    .fetch_optional(pool)
    .await?;

    Ok(macro_id)
}

const CRM_REFERENCE_BATCH_SIZE: usize = 500;

/// Returns `true` when any requested company or contact ID names an existing
/// private CRM record (or a contact under a private company) that `viewer`
/// cannot view (`None` restricts team/channel bots to Team-visible records).
/// Team-visible records (including archived ones) and missing IDs return `false`.
pub async fn has_invisible_private_crm_reference(
    pool: &Pool<Postgres>,
    viewer: Option<&str>,
    company_ids: &[Uuid],
    contact_ids: &[Uuid],
) -> anyhow::Result<bool> {
    let max_chunks = company_ids
        .chunks(CRM_REFERENCE_BATCH_SIZE)
        .len()
        .max(contact_ids.chunks(CRM_REFERENCE_BATCH_SIZE).len());
    if max_chunks == 0 {
        return Ok(false);
    }
    for idx in 0..max_chunks {
        let co_start = (idx * CRM_REFERENCE_BATCH_SIZE).min(company_ids.len());
        let co_end = (co_start + CRM_REFERENCE_BATCH_SIZE).min(company_ids.len());
        let ct_start = (idx * CRM_REFERENCE_BATCH_SIZE).min(contact_ids.len());
        let ct_end = (ct_start + CRM_REFERENCE_BATCH_SIZE).min(contact_ids.len());
        let companies = &company_ids[co_start..co_end];
        let contacts = &contact_ids[ct_start..ct_end];
        if companies.is_empty() && contacts.is_empty() {
            continue;
        }
        let mut tx = pool.begin().await?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *tx)
            .await?;
        let found = sqlx::query_scalar!(
            r#"
            SELECT EXISTS (
                SELECT 1
                FROM (
                    SELECT id, team_id, hidden, visibility, user_id
                    FROM crm_companies
                    WHERE id = ANY($2)
                    OFFSET 0
                ) c
                WHERE c.visibility = 'private'
                  AND NOT (
                      c.user_id = $1
                      AND EXISTS (
                          SELECT 1
                          FROM team_user tu
                          WHERE tu.team_id = c.team_id
                            AND tu.user_id = $1
                            AND (tu.crm_access OR tu.team_role <> 'member')
                            AND (NOT c.hidden OR tu.team_role <> 'member')
                      )
                  )
                UNION ALL
                SELECT 1
                FROM (
                    SELECT id, team_id, company_id, hidden, visibility, user_id
                    FROM crm_contacts
                    WHERE id = ANY($3)
                    OFFSET 0
                ) ct
                LEFT JOIN crm_companies co ON co.id = ct.company_id
                WHERE (ct.visibility = 'private' OR co.visibility = 'private')
                  AND NOT (
                      (ct.visibility = 'team' OR ct.user_id = $1)
                      AND (
                          co.visibility IS DISTINCT FROM 'private'
                          OR (co.team_id = ct.team_id AND co.user_id = $1)
                      )
                      AND EXISTS (
                          SELECT 1
                          FROM team_user tu
                          WHERE tu.team_id = ct.team_id
                            AND tu.user_id = $1
                            AND (tu.crm_access OR tu.team_role <> 'member')
                            AND (
                                tu.team_role <> 'member'
                                OR (NOT ct.hidden AND co.hidden IS NOT TRUE)
                            )
                      )
                  )
            ) AS "found!"
            "#,
            viewer,
            companies,
            contacts,
        )
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        if found {
            return Ok(true);
        }
    }
    Ok(false)
}
