WITH user_source_ids AS (
    SELECT cp.channel_id::text AS source_id FROM comms_channel_participants cp
    WHERE cp.user_id = $1 AND cp.left_at IS NULL
    UNION ALL SELECT team_id::text FROM team_user WHERE user_id = $1
    UNION ALL SELECT $1
)
SELECT r.id, r.table_id, row_table.database_id, r.position, r.created_by,
    row_database.user_id AS owner_id, r.created_at, r.updated_at,
    NULLIF(BTRIM(
        CASE title_cell.values ->> 'type'
            WHEN 'String' THEN title_cell.values ->> 'value'
            WHEN 'Number' THEN title_cell.values ->> 'value'
            WHEN 'SelectOption' THEN COALESCE(title_option.string_value, title_option.number_value::text)
            ELSE NULL
        END
    ), '') AS title,
    row_table.name AS table_name,
    row_database.name AS database_name,
    row_database.appearance AS "appearance: sqlx::types::Json<entity_kind::EntityAppearance>"
FROM database_rows r
JOIN database_tables row_table ON row_table.id = r.table_id
JOIN database_entities row_database ON row_database.database_id = row_table.database_id
LEFT JOIN LATERAL (
    SELECT tc.property_definition_id
    FROM database_columns tc
    WHERE tc.table_id = r.table_id
    ORDER BY tc.position, tc.id
    LIMIT 1
) AS title_column ON TRUE
LEFT JOIN entity_properties title_cell
  ON title_cell.entity_id = r.id::text
 AND title_cell.entity_type = 'DATABASE_ROW'
 AND title_cell.property_definition_id = title_column.property_definition_id
LEFT JOIN property_options title_option
  ON title_cell.values ->> 'type' = 'SelectOption'
 AND title_option.property_definition_id = title_column.property_definition_id
 AND title_option.id = (CASE
     WHEN (title_cell.values -> 'value' ->> 0) ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
     THEN title_cell.values -> 'value' ->> 0
 END)::uuid
WHERE r.id = ANY($2)
    AND row_database.trashed_at IS NULL
    AND (
        EXISTS (SELECT 1 FROM entity_access ea
            WHERE ea.entity_id = row_database.database_id AND ea.entity_type = 'database'
            AND ea.source_id IN (SELECT source_id FROM user_source_ids))
        -- Editors of a live form over the database edit its rows; viewers
        -- read them when the form shares its responses.
        OR EXISTS (SELECT 1 FROM forms f
            JOIN entity_access ea ON ea.entity_id = f.id AND ea.entity_type = 'form'
            WHERE f.database_id = row_database.database_id AND f.trashed_at IS NULL
            AND (ea.access_level IN ('edit', 'owner')
                OR (ea.access_level = 'view' AND f.responses_visible))
            AND ea.source_id IN (SELECT source_id FROM user_source_ids))
        -- Anyone the database's live artifact is shared with reads its rows;
        -- the artifact's link share grants nothing here.
        OR EXISTS (SELECT 1 FROM artifacts a
            JOIN "Document" doc ON doc.id = a.document_id
            JOIN entity_access ea ON ea.entity_id::text = a.document_id AND ea.entity_type = 'document'
            WHERE a.database_id = row_database.database_id AND doc."deletedAt" IS NULL
            AND ea.source_id IN (SELECT source_id FROM user_source_ids))
    )
ORDER BY r.created_at DESC, r.id DESC
