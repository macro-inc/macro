-- After connection_stores_keyed_by_integration's down migration: no store
-- has integration_id, its functions are gone, the integration_apps rows it
-- added are gone, and every connection is still there.
DO $$
BEGIN
    ASSERT NOT EXISTS (
        SELECT 1 FROM information_schema.columns
        WHERE column_name = 'integration_id'
          AND table_name IN ('connector_connections', 'connector_grants', 'composio_connections',
                             'nango_connections', 'pipedream_mcp_connections', 'github_links')),
           'a store kept integration_id';
    ASSERT to_regprocedure('connection_integration_id(text, text, text)') IS NULL;
    ASSERT to_regprocedure('set_connection_integration_id()') IS NULL;
    ASSERT NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'mcp_overlays_app_slug_fkey');
    ASSERT NOT EXISTS (SELECT 1 FROM integration_apps WHERE id = 'put_since_split');
    ASSERT NOT EXISTS (SELECT 1 FROM integration_catalog_history
                       WHERE set_by = 'migration:connection_stores_keyed_by_integration');
    ASSERT (SELECT count(*) FROM connector_connections WHERE user_id = 'macro|keys@example.com') = 4;
    ASSERT (SELECT count(*) FROM connector_grants WHERE user_id = 'macro|keys@example.com') = 4;
    ASSERT (SELECT count(*) FROM composio_connections WHERE user_id = 'macro|keys@example.com') = 3;
    ASSERT (SELECT count(*) FROM nango_connections WHERE user_id = 'macro|keys@example.com') = 2;
    ASSERT (SELECT count(*) FROM pipedream_mcp_connections WHERE user_id = 'macro|keys@example.com') = 4;
    ASSERT (SELECT count(*) FROM github_links WHERE macro_id = 'macro|keys@example.com') = 1;
END $$;
