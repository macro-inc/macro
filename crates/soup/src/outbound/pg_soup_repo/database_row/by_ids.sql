WITH user_source_ids AS (
    SELECT cp.channel_id::text AS source_id FROM comms_channel_participants cp
    WHERE cp.user_id = $1 AND cp.left_at IS NULL
    UNION ALL SELECT team_id::text FROM team_user WHERE user_id = $1
    UNION ALL SELECT $1
)
SELECT r.id, r.table_id, row_table.database_id, r.position, r.created_by,
    row_database.user_id AS owner_id, r.created_at, r.updated_at
FROM database_rows r
JOIN database_tables row_table ON row_table.id = r.table_id
JOIN database_entities row_database ON row_database.database_id = row_table.database_id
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
