-- After catalog_composio_serves_meta_ads: Composio serves Meta Ads (its
-- `metaads` toolkit) and everything that served before still does; the
-- added row is in the history as it is now.
DO $$
DECLARE
    unexpected text[];
BEGIN
    CREATE TEMPORARY TABLE serving_expected AS
    SELECT integration_id, source FROM meta_ads_serving_before
    UNION ALL SELECT 'meta_ads', 'composio';

    SELECT array_agg(format('%s:%s', source, integration_id)) INTO unexpected
    FROM ((SELECT integration_id, source FROM integrations WHERE status IN ('healthy', 'degraded')
           EXCEPT SELECT * FROM serving_expected)
          UNION ALL
          (SELECT * FROM serving_expected
           EXCEPT SELECT integration_id, source FROM integrations
                  WHERE status IN ('healthy', 'degraded'))) AS differing;
    ASSERT unexpected IS NULL, format('serving differs from expected: %s', unexpected);

    ASSERT (SELECT source_app FROM integrations
            WHERE integration_id = 'meta_ads' AND source = 'composio') = 'metaads';
    ASSERT EXISTS (
        SELECT 1 FROM integration_catalog_history AS history
        JOIN integrations AS row USING (integration_id, source)
        WHERE history.set_by = 'migration:catalog_composio_serves_meta_ads'
          AND row.integration_id = 'meta_ads' AND row.source = 'composio'
          AND history.after = to_jsonb(row)),
        'the change is not in the history';

    DROP TABLE serving_expected;
END $$;
