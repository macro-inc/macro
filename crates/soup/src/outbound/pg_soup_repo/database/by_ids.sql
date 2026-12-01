WITH user_source_ids AS (
    SELECT cp.channel_id::text AS source_id FROM comms_channel_participants cp
    WHERE cp.user_id = $1 AND cp.left_at IS NULL
    UNION ALL SELECT team_id::text FROM team_user WHERE user_id = $1
    UNION ALL SELECT $1
)
SELECT de.database_id AS id, de.name, de.user_id AS owner_id,
    de.appearance AS "appearance: sqlx::types::Json<model_entity::EntityAppearance>",
    de.project_id, de.created_at, de.updated_at, de.trashed_at,
    EXISTS (
        SELECT 1 FROM forms hidden_form
        WHERE hidden_form.database_id = de.database_id AND hidden_form.is_hidden_in_drive
    ) AS "is_hidden_in_drive!"
FROM database_entities de
WHERE de.database_id = ANY($2)
    AND de.trashed_at IS NULL
    AND (
        EXISTS (SELECT 1 FROM entity_access ea
            WHERE ea.entity_id = de.database_id AND ea.entity_type = 'database'
            AND ea.source_id = ANY(ARRAY(SELECT source_id FROM user_source_ids))
            -- Per candidate: without it Postgres hashes the viewer's whole
            -- accessible set.
            OFFSET 0)
        -- Editors of a live form over the database reach it; viewers do
        -- when the form shares its responses.
        OR EXISTS (SELECT 1 FROM forms f
            JOIN entity_access ea ON ea.entity_id = f.id AND ea.entity_type = 'form'
            WHERE f.database_id = de.database_id AND f.trashed_at IS NULL
            AND (ea.access_level IN ('edit', 'owner')
                OR (ea.access_level = 'view' AND f.responses_visible))
            AND ea.source_id = ANY(ARRAY(SELECT source_id FROM user_source_ids))
            -- Per candidate: without it Postgres hashes the viewer's whole
            -- accessible set.
            OFFSET 0)
    )
ORDER BY de.updated_at DESC, de.database_id DESC
