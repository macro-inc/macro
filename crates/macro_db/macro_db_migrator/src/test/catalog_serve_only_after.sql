-- After catalog_serve_connect_native_composio: the catalog serves exactly
-- Connect's apps as before, GitHub on native and the Composio apps Connect
-- does not serve; nothing was deleted and every change is in the history.
DO $$
DECLARE
    unexpected text[];
BEGIN
    -- The serving rows, whatever their source's status: a source turned on
    -- later serves nothing more.
    CREATE TEMPORARY TABLE serving_now AS
    SELECT integration_id, source FROM integrations WHERE status IN ('healthy', 'degraded');

    -- Exactly the expected set.
    CREATE TEMPORARY TABLE serving_expected AS
    SELECT integration_id, source FROM serve_only_rows_before
    WHERE source = 'macro_connect' AND status IN ('healthy', 'degraded')
    UNION ALL SELECT 'github', 'native'
    UNION ALL SELECT app, 'composio' FROM unnest(ARRAY['google_calendar', 'google_meet', 'slack']) AS app;

    SELECT array_agg(format('%s:%s +', source, integration_id)) INTO unexpected
    FROM (SELECT * FROM serving_now EXCEPT SELECT * FROM serving_expected) AS extra;
    ASSERT unexpected IS NULL, format('serving beyond the expected set: %s', unexpected);
    SELECT array_agg(format('%s:%s -', source, integration_id)) INTO unexpected
    FROM (SELECT * FROM serving_expected EXCEPT SELECT * FROM serving_now) AS missing;
    ASSERT unexpected IS NULL, format('expected but not serving: %s', unexpected);

    -- Spelled out: no built-in directory, Nango or Pipedream app serves;
    -- Composio serves its list but what Connect serves (Google Docs, Drive
    -- and Sheets).
    ASSERT NOT EXISTS (SELECT 1 FROM serving_now
                       WHERE source IN ('nango', 'pipedream', 'custom')
                          OR (source = 'native' AND integration_id <> 'github')),
           'a directory, Nango or Pipedream app still serves';
    ASSERT (SELECT array_agg(integration_id ORDER BY integration_id) FROM serving_now
            WHERE source = 'composio') = ARRAY['google_calendar', 'google_meet', 'slack'],
           'Composio serves other than its list';
    ASSERT (SELECT count(*) FROM serving_now WHERE source = 'native') = 1,
           'native serves other than GitHub';
    ASSERT (SELECT count(*) FROM serving_now WHERE source = 'native'
            AND integration_id IN (SELECT app_slug FROM mcp_overlays WHERE app_slug <> 'github')) = 0;
    ASSERT (SELECT count(*) FROM serving_now WHERE source = 'macro_connect') > 30;

    -- Composio is on; every other source as it was.
    ASSERT (SELECT status FROM sources WHERE id = 'composio') = 'healthy';
    ASSERT NOT EXISTS (
        SELECT 1 FROM sources JOIN serve_only_sources_before AS before USING (id)
        WHERE id <> 'composio' AND to_jsonb(sources) <> to_jsonb(before)),
        'a source other than Composio changed';

    -- Nothing deleted; Connect's rows untouched; stopped rows are
    -- deprecating (their connections keep working), never deprecated.
    ASSERT NOT EXISTS (
        SELECT 1 FROM serve_only_rows_before AS before
        WHERE NOT EXISTS (SELECT 1 FROM integrations AS row
                          WHERE row.integration_id = before.integration_id
                            AND row.source = before.source
                            AND row.source_app = before.source_app)),
        'a row was deleted';
    ASSERT NOT EXISTS (
        SELECT 1 FROM integrations AS row JOIN serve_only_rows_before AS before
            USING (integration_id, source)
        WHERE row.source = 'macro_connect' AND to_jsonb(row) <> to_jsonb(before)),
        'a Connect row changed';
    ASSERT NOT EXISTS (
        SELECT 1 FROM integrations AS row JOIN serve_only_rows_before AS before
            USING (integration_id, source)
        WHERE row.status = 'deprecated' AND before.status <> 'deprecated'),
        'a row went deprecated';
    -- The only new rows are Composio's list.
    ASSERT NOT EXISTS (
        SELECT 1 FROM integrations AS row
        WHERE NOT EXISTS (SELECT 1 FROM serve_only_rows_before AS before
                          WHERE before.integration_id = row.integration_id
                            AND before.source = row.source)
          AND NOT (row.source = 'composio' AND row.integration_id IN
                   ('google_calendar', 'google_docs', 'google_drive', 'google_meet',
                    'google_sheets', 'slack'))),
        'a row outside the Composio list was added';

    -- Every row it changed or added is in the history, as it left it.
    ASSERT NOT EXISTS (
        SELECT 1 FROM integrations AS row
        WHERE row.status_set_by = 'migration:catalog_serve_connect_native_composio'
          AND NOT EXISTS (
              SELECT 1 FROM integration_catalog_history AS history
              WHERE history.set_by = row.status_set_by
                AND history.integration_id = row.integration_id
                AND history.source = row.source
                AND history.after = to_jsonb(row)
                AND history.reason <> '')),
        'a change is not in the history';
    ASSERT (SELECT count(*) FROM integrations
            WHERE status_set_by = 'migration:catalog_serve_connect_native_composio')
           = (SELECT count(DISTINCT (integration_id, source)) FROM integration_catalog_history
              WHERE set_by = 'migration:catalog_serve_connect_native_composio'
                AND kind = 'integration');

    DROP TABLE serving_now;
    DROP TABLE serving_expected;
END $$;
