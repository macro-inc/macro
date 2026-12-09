//! Inverse lookup of the same flattened aliases used to resolve old CRM ids.

use entity_access_core::models::MergedCrmIds;
use entity_kind::EntityType;
use sqlx::PgPool;
use uuid::Uuid;

/// Find retired ids for the requested current records; this grants no access.
#[tracing::instrument(err, skip_all, fields(entity_count = entities.len() as i64))]
pub(crate) async fn merged_history_ids(
    pool: &PgPool,
    entities: &[(EntityType, String)],
) -> Result<MergedCrmIds, sqlx::Error> {
    let mut companies = Vec::<Uuid>::new();
    let mut contacts = Vec::<Uuid>::new();
    for (kind, id) in entities {
        let Ok(id) = id.parse() else { continue };
        match kind {
            EntityType::CrmCompany => companies.push(id),
            EntityType::CrmContact => contacts.push(id),
            _ => {}
        }
    }
    let mut merged = MergedCrmIds::default();
    if companies.is_empty() && contacts.is_empty() {
        return Ok(merged);
    }
    // Repeated merges flatten aliases to the last survivor. The inverse
    // indexes bound this read to those records' history, with no team scan.
    let mut tx = pool.begin().await?;
    sqlx::query!("SET LOCAL statement_timeout = '5s'")
        .execute(&mut *tx)
        .await?;
    // Immediately after imports, stale alias statistics can estimate every
    // row belongs to one survivor and choose a full scan even for one id.
    // These equality lookups must use the inverse indexes; scope the planner
    // setting to this transaction so other access queries keep their plans.
    sqlx::query!("SET LOCAL enable_seqscan = off")
        .execute(&mut *tx)
        .await?;
    let rows = sqlx::query!(
        r#"SELECT true AS "company!", retired_id AS "retired_id!", company_id AS "current_id!"
           FROM crm_company_aliases WHERE company_id = ANY($1)
           UNION ALL
           SELECT false, retired_id, contact_id
           FROM crm_contact_aliases WHERE contact_id = ANY($2)"#,
        &companies,
        &contacts,
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    for row in rows {
        let kind = if row.company {
            EntityType::CrmCompany
        } else {
            EntityType::CrmContact
        };
        merged.insert(kind, row.retired_id, row.current_id);
    }
    Ok(merged)
}
