-- What code from before catalog_split_integration_apps runs against
-- `integrations` (crates/integrations/integration_catalog/src/store.rs at the
-- time), against the view: each statement works and lands in
-- integration_sources. Run in a transaction the test rolls back.
DO $$
DECLARE
    locked text[];
    before_row jsonb;
    after_row jsonb;
    added jsonb;
BEGIN
    -- load_tables
    PERFORM integration_id, source, source_app, status::text AS status, user_copy,
            part_of, endpoints, status_since, status_set_by
    FROM integrations ORDER BY integration_id, source;

    -- write_rows: lock every row of the integrations a change touches.
    SELECT array_agg(integration_id) INTO locked FROM (
        SELECT integration_id FROM integrations
        WHERE integration_id = ANY(ARRAY['slack', 'linear'])
        ORDER BY integration_id, source
        FOR UPDATE) AS rows;
    ASSERT 'slack' = ANY(locked) AND 'linear' = ANY(locked);

    -- write_rows: the row before, the upsert, its history.
    SELECT to_jsonb(integrations) INTO before_row FROM integrations
    WHERE integration_id = 'slack' AND source = 'composio';
    ASSERT before_row IS NOT NULL;

    INSERT INTO integrations
        (integration_id, source, source_app, status, user_copy, part_of, endpoints, status_set_by)
    VALUES ('slack', 'composio', before_row->>'source_app', 'deprecating'::text::serving_status,
            'Reconnect Slack.', NULL, '{}', 'operator@test')
    ON CONFLICT (integration_id, source) DO UPDATE SET
        source_app = EXCLUDED.source_app,
        status = EXCLUDED.status,
        user_copy = EXCLUDED.user_copy,
        part_of = EXCLUDED.part_of,
        endpoints = EXCLUDED.endpoints,
        status_since = CASE WHEN integrations.status = EXCLUDED.status
                            THEN integrations.status_since ELSE now() END,
        status_set_by = CASE WHEN integrations.status = EXCLUDED.status
                             THEN integrations.status_set_by ELSE EXCLUDED.status_set_by END
    RETURNING to_jsonb(integrations) INTO after_row;
    ASSERT after_row->>'status' = 'deprecating' AND after_row->>'status_set_by' = 'operator@test',
           after_row::text;
    ASSERT after_row - 'status' - 'status_set_by' - 'status_since' - 'user_copy'
           = before_row - 'status' - 'status_set_by' - 'status_since' - 'user_copy',
           'the upsert changed more than it set';

    INSERT INTO integration_catalog_history
        (set_by, reason, kind, integration_id, source, before, after)
    VALUES ('operator@test', 'old code', 'integration', 'slack', 'composio', before_row, after_row);

    -- A new row through the view.
    INSERT INTO integrations
        (integration_id, source, source_app, status, user_copy, part_of, endpoints, status_set_by)
    VALUES ('split_new_app', 'nango', 'split-new-app', 'deprecating'::text::serving_status,
            NULL, NULL, '{}', 'operator@test')
    ON CONFLICT (integration_id, source) DO UPDATE SET source_app = EXCLUDED.source_app
    RETURNING to_jsonb(integrations) INTO added;
    ASSERT added->>'integration_id' = 'split_new_app';

    -- Both landed in the table, as the view shows them.
    ASSERT (SELECT to_jsonb(row) FROM integration_sources AS row
            WHERE integration_id = 'slack' AND source = 'composio') = after_row;
    ASSERT (SELECT to_jsonb(row) FROM integration_sources AS row
            WHERE integration_id = 'split_new_app') = added;

    -- write_source is unchanged (the sources table), and its history too.
    INSERT INTO integration_catalog_history (set_by, reason, kind, source, before, after)
    SELECT 'operator@test', 'old code', 'source', id, to_jsonb(sources), to_jsonb(sources)
    FROM sources WHERE id = 'nango';
END $$;
