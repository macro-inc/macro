//! Retired company deal definition ids recorded by the additive CRM deal copy.

use sqlx::PgPool;
use uuid::Uuid;

pub(super) async fn retired_definitions(
    pool: &PgPool,
    definitions: &[Uuid],
) -> anyhow::Result<Vec<Uuid>> {
    if definitions.is_empty() {
        return Ok(Vec::new());
    }
    Ok(sqlx::query_scalar!(
        r#"SELECT property_definition_id FROM crm_retired_company_deal_definitions
           WHERE property_definition_id = ANY($1::uuid[])"#,
        definitions,
    )
    .fetch_all(pool)
    .await?)
}
