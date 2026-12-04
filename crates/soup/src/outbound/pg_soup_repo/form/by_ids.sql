WITH user_source_ids AS (
    SELECT cp.channel_id::text AS source_id FROM comms_channel_participants cp
    WHERE cp.user_id = $1 AND cp.left_at IS NULL
    UNION ALL SELECT team_id::text FROM team_user WHERE user_id = $1
    UNION ALL SELECT $1
)
SELECT fm.id,
    -- A form that created its database goes by that database's name.
    COALESCE(CASE WHEN fm.name_follows_database THEN (SELECT fde.name FROM database_entities fde WHERE fde.database_id = fm.database_id) END, fm.name) AS "name!", fm.description, fm.owner_id,
    fm.appearance AS "appearance: sqlx::types::Json<model_entity::EntityAppearance>",
    fm.database_id, fm.table_id, fm.status, fm.audience, fm.is_hidden_in_drive,
    fm.project_id, fm.created_at, fm.updated_at, fm.trashed_at
FROM forms fm
WHERE fm.id = ANY($2)
    AND fm.trashed_at IS NULL
    AND EXISTS (SELECT 1 FROM entity_access ea
        WHERE ea.entity_id = fm.id AND ea.entity_type = 'form'
        AND ea.source_id = ANY(ARRAY(SELECT source_id FROM user_source_ids))
        -- Per candidate: without it Postgres hashes the viewer's whole
        -- accessible set.
        OFFSET 0)
ORDER BY fm.updated_at DESC, fm.id DESC
