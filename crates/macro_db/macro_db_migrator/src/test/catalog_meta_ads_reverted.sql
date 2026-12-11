-- After the down migration of catalog_composio_serves_meta_ads: what served
-- before serves again; the Meta Ads row stays, deprecating.
DO $$
BEGIN
    ASSERT NOT EXISTS (
        (SELECT integration_id, source FROM integrations WHERE status IN ('healthy', 'degraded')
         EXCEPT SELECT * FROM meta_ads_serving_before)
        UNION ALL
        (SELECT * FROM meta_ads_serving_before
         EXCEPT SELECT integration_id, source FROM integrations
                WHERE status IN ('healthy', 'degraded'))),
        'serving differs from before';
    ASSERT (SELECT status::text FROM integrations
            WHERE integration_id = 'meta_ads' AND source = 'composio') = 'deprecating';
    ASSERT EXISTS (
        SELECT 1 FROM integration_catalog_history
        WHERE set_by = 'migration:catalog_composio_serves_meta_ads.down'
          AND integration_id = 'meta_ads'),
        'the revert is not in the history';
END $$;
