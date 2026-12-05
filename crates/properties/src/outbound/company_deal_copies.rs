//! Facts recorded by the additive CRM company-deal copy.

use sqlx::PgPool;
use uuid::Uuid;

pub(super) async fn copied_properties(
    pool: &PgPool,
    companies: &[Uuid],
) -> anyhow::Result<Vec<(Uuid, Uuid)>> {
    if companies.is_empty() {
        return Ok(Vec::new());
    }
    let rows = sqlx::query!(
        r#"SELECT l.company_id, ep.property_definition_id
           FROM unnest($1::uuid[]) requested(id)
           JOIN crm_company_deal_copies l ON l.company_id = requested.id
           JOIN entity_properties ep ON ep.entity_id = requested.id::text
             AND ep.entity_type = 'COMPANY'
           WHERE l.source_values -> ep.property_definition_id::text = ep.values
             AND (ep.values ->> 'type' <> 'SelectOption' OR
               lower(trim(coalesce(
                 CASE WHEN ep.property_definition_id = '00000001-0000-0000-0000-000000000010' THEN (
                   SELECT mapped.string_value FROM crm_companies company
                   JOIN team_crm_settings settings ON settings.team_id = company.team_id
                   JOIN property_options mapped ON mapped.id = (CASE
                     WHEN (settings.legacy_stage_ids ->> (ep.values -> 'value' ->> 0))
                       ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
                     THEN settings.legacy_stage_ids ->> (ep.values -> 'value' ->> 0) END)::uuid
                   JOIN property_definitions definition ON definition.id = mapped.property_definition_id
                     AND definition.team_id = company.team_id AND definition.display_name = 'Deal Stage'
                     AND NOT definition.is_system AND definition.data_type = 'SELECT_STRING'
                     AND NOT definition.is_multi_select
                   WHERE company.id = l.company_id
                 ) END,
                 (SELECT o.string_value FROM property_options o
                  WHERE o.id = (CASE WHEN (ep.values -> 'value' ->> 0) ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$' THEN ep.values -> 'value' ->> 0 END)::uuid
                    AND o.property_definition_id = ep.property_definition_id)
               ))) = lower(trim(l.stage_label)))"#,
        companies,
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| (row.company_id, row.property_definition_id))
        .collect())
}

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
