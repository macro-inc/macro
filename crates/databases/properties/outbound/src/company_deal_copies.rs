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
    // Resolve Stage with the same precedence as the company-deal copy
    // (direct team Deal Stage, then legacy_stage_ids mapping, then
    // case-insensitive team option label; system label directly only when
    // the team has no custom Deal Stage). Fence each per-company lookup
    // behind the requested ids so stale statistics cannot flip to scans.
    let rows = sqlx::query!(
        r#"SELECT
               l.company_id AS "company_id!",
               ep.property_definition_id AS "property_definition_id!"
           FROM (SELECT DISTINCT id FROM unnest($1::uuid[]) requested(id)) requested
           JOIN LATERAL (
             SELECT l.company_id, l.source_values, l.stage_label
             FROM crm_company_deal_copies l
             WHERE l.company_id = requested.id
             OFFSET 0
           ) l ON true
           JOIN LATERAL (
             SELECT company.team_id
             FROM crm_companies company
             WHERE company.id = l.company_id
             OFFSET 0
           ) company ON true
           LEFT JOIN LATERAL (
             SELECT settings.legacy_stage_ids
             FROM team_crm_settings settings
             WHERE settings.team_id = company.team_id
               AND l.stage_label IS NOT NULL
             OFFSET 0
           ) settings ON true
           LEFT JOIN LATERAL (
             SELECT definition.id
             FROM property_definitions definition
             WHERE definition.team_id = company.team_id
               AND definition.display_name = 'Deal Stage'
               AND NOT definition.is_system
               AND definition.data_type = 'SELECT_STRING'
               AND definition.data_type <> 'TAG'
               AND NOT definition.is_multi_select
               AND l.stage_label IS NOT NULL
             OFFSET 0
           ) team_def ON true
           LEFT JOIN LATERAL (
             SELECT ep_direct.values, option.string_value AS stage_label
             FROM entity_properties ep_direct
             JOIN LATERAL (
               SELECT option.string_value
               FROM property_options option
               WHERE option.property_definition_id = team_def.id
                 AND option.id = (CASE
                   WHEN ep_direct.values ->> 'type' = 'SelectOption'
                     AND (ep_direct.values -> 'value' ->> 0)
                       ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
                   THEN ep_direct.values -> 'value' ->> 0 END)::uuid
               OFFSET 0
             ) option ON true
             WHERE team_def.id IS NOT NULL
               AND ep_direct.entity_id = l.company_id::text
               AND ep_direct.entity_type = 'COMPANY'
               AND ep_direct.property_definition_id = team_def.id
             OFFSET 0
           ) direct_stage ON true
           LEFT JOIN LATERAL (
             SELECT ep_sys.values
             FROM entity_properties ep_sys
             WHERE l.stage_label IS NOT NULL
               AND direct_stage.stage_label IS NULL
               AND ep_sys.entity_id = l.company_id::text
               AND ep_sys.entity_type = 'COMPANY'
               AND ep_sys.property_definition_id = '00000001-0000-0000-0000-000000000010'
               AND ep_sys.values ->> 'type' = 'SelectOption'
             OFFSET 0
           ) sys_stage ON true
           LEFT JOIN LATERAL (
             SELECT CASE
               WHEN team_def.id IS NULL THEN (
                 SELECT so.string_value
                 FROM property_options so
                 WHERE so.property_definition_id = '00000001-0000-0000-0000-000000000010'
                   AND so.id = (CASE
                     WHEN (sys_stage.values -> 'value' ->> 0)
                       ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
                     THEN sys_stage.values -> 'value' ->> 0 END)::uuid
               )
               ELSE coalesce(
                 direct_stage.stage_label,
                 (
                   SELECT mapped.string_value
                   FROM property_options mapped
                   WHERE mapped.property_definition_id = team_def.id
                     AND mapped.id = (CASE
                       WHEN (settings.legacy_stage_ids ->> (sys_stage.values -> 'value' ->> 0))
                         ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
                       THEN settings.legacy_stage_ids ->> (sys_stage.values -> 'value' ->> 0) END)::uuid
                 ),
                 (
                   SELECT matched.string_value
                   FROM (
                     SELECT so.string_value
                     FROM property_options so
                     WHERE so.property_definition_id = '00000001-0000-0000-0000-000000000010'
                       AND so.id = (CASE
                         WHEN (sys_stage.values -> 'value' ->> 0)
                           ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
                         THEN sys_stage.values -> 'value' ->> 0 END)::uuid
                     OFFSET 0
                   ) so
                   JOIN LATERAL (
                     SELECT option.string_value, option.display_order, option.id
                     FROM property_options option
                     WHERE option.property_definition_id = team_def.id
                       AND lower(option.string_value) = lower(so.string_value)
                     OFFSET 0
                   ) matched ON true
                   ORDER BY matched.display_order, matched.id
                   LIMIT 1
                 )
               )
             END AS stage_label
             WHERE l.stage_label IS NOT NULL
           ) resolved_stage ON true
           CROSS JOIN LATERAL jsonb_each(l.source_values) AS snapshot(definition_id, values)
           CROSS JOIN LATERAL (
             SELECT ep.property_definition_id, ep.values
             FROM entity_properties ep
             WHERE ep.entity_id = l.company_id::text
               AND ep.entity_type = 'COMPANY'
               AND ep.property_definition_id = (CASE
                 WHEN snapshot.definition_id
                   ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
                 THEN snapshot.definition_id END)::uuid
             OFFSET 0
           ) ep
           WHERE ep.values = snapshot.values
             AND (
               ep.property_definition_id IN (
                 '00000001-0000-0000-0000-000000000011',
                 '00000001-0000-0000-0000-000000000012'
               )
               OR (
                 ep.values ->> 'type' = 'SelectOption'
                 AND (
                   ep.property_definition_id = '00000001-0000-0000-0000-000000000010'
                   OR ep.property_definition_id = team_def.id
                 )
                 AND l.stage_label IS NOT NULL
                 AND (
                   (direct_stage.stage_label IS NOT NULL
                     AND l.source_values -> team_def.id::text = direct_stage.values)
                   OR (direct_stage.stage_label IS NULL
                     AND l.source_values -> '00000001-0000-0000-0000-000000000010' = sys_stage.values)
                 )
                 AND lower(trim(resolved_stage.stage_label)) = lower(trim(l.stage_label))
               )
             )"#,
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
