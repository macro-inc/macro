-- After catalog_composio_serves_only_slack: the catalog serves exactly
-- Connect's apps as the seed left them, GitHub on native and Slack on
-- Composio; the Composio rows that stopped are deprecating, none deleted.
DO $$
DECLARE
    unexpected text[];
BEGIN
    CREATE TEMPORARY TABLE serving_now AS
    SELECT integration_id, source FROM integrations WHERE status IN ('healthy', 'degraded');
    CREATE TEMPORARY TABLE serving_expected AS
    SELECT integration_id, source FROM serve_only_rows_before
    WHERE source = 'macro_connect' AND status IN ('healthy', 'degraded')
    UNION ALL SELECT 'github', 'native'
    UNION ALL SELECT 'slack', 'composio';

    SELECT array_agg(format('%s:%s +', source, integration_id)) INTO unexpected
    FROM (SELECT * FROM serving_now EXCEPT SELECT * FROM serving_expected) AS extra;
    ASSERT unexpected IS NULL, format('serving beyond the expected set: %s', unexpected);
    SELECT array_agg(format('%s:%s -', source, integration_id)) INTO unexpected
    FROM (SELECT * FROM serving_expected EXCEPT SELECT * FROM serving_now) AS missing;
    ASSERT unexpected IS NULL, format('expected but not serving: %s', unexpected);

    ASSERT (SELECT array_agg(integration_id) FROM serving_now WHERE source = 'composio')
           = ARRAY['slack'], 'Composio serves other than Slack';
    ASSERT (SELECT status FROM sources WHERE id = 'composio') = 'healthy';
    ASSERT (SELECT array_agg(status::text ORDER BY integration_id) FROM integrations
            WHERE source = 'composio' AND integration_id IN ('google_calendar', 'google_meet'))
           = ARRAY['deprecating', 'deprecating'], 'a stopped Composio row is not deprecating';
    ASSERT NOT EXISTS (
        SELECT 1 FROM serve_only_rows_before AS before
        WHERE NOT EXISTS (SELECT 1 FROM integrations AS row
                          WHERE row.integration_id = before.integration_id
                            AND row.source = before.source)),
        'a row was deleted';
    ASSERT NOT EXISTS (
        SELECT 1 FROM integrations AS row
        WHERE row.status_set_by = 'migration:catalog_composio_serves_only_slack'
          AND NOT EXISTS (
              SELECT 1 FROM integration_catalog_history AS history
              WHERE history.set_by = row.status_set_by
                AND history.integration_id = row.integration_id
                AND history.source = row.source
                AND history.after = to_jsonb(row))),
        'a change is not in the history';

    DROP TABLE serving_now;
    DROP TABLE serving_expected;
END $$;
