-- After catalog_drop_products: no row of a product is left, each deleted
-- one recorded; part_of must be NULL; every connection names its
-- integration (a product's connections their integration's, a key nothing
-- names its own new app, recorded), NOT NULL; every catalog row's
-- integration has an app, by a validated foreign key.
DO $$
DECLARE
    keyed jsonb;
BEGIN
    ASSERT NOT EXISTS (
        SELECT 1 FROM integration_sources
        WHERE part_of IS NOT NULL
           OR integration_id IN ('google_docs', 'google_drive', 'google_sheets',
                                 'microsoft_bookings', 'microsoft_entra-id', 'microsoft_excel',
                                 'microsoft_onedrive', 'microsoft_onenote', 'microsoft_sharepoint')),
           'a product row is left';
    -- Connect's 9, Composio's 3 and Pipedream's (Google's 3, Microsoft's 4
    -- with Entra ID, which catalog_retire_pipedream folded onto it).
    ASSERT (SELECT count(DISTINCT (integration_id, source)) FROM integration_catalog_history
            WHERE set_by = 'migration:catalog_drop_products' AND kind = 'integration'
              AND after IS NULL AND before IS NOT NULL)
           = (SELECT count(*) FROM legacy_product_source_apps),
           'not every deleted product row is recorded';
    ASSERT (SELECT count(*) FROM legacy_product_source_apps WHERE source = 'macro_connect') = 9;
    ASSERT (SELECT count(*) FROM legacy_product_source_apps WHERE source = 'composio') = 3;
    ASSERT (SELECT count(*) FROM legacy_product_source_apps WHERE source = 'pipedream') >= 6,
           (SELECT string_agg(source_app, ',') FROM legacy_product_source_apps WHERE source = 'pipedream');
    ASSERT EXISTS (SELECT 1 FROM integration_sources WHERE integration_id = 'google'
                   AND source = 'macro_connect' AND status = 'healthy');

    SELECT jsonb_object_agg(provider_id, integration_id) INTO keyed FROM connector_connections
    WHERE user_id = 'macro|keys@example.com';
    ASSERT keyed = '{"google": "google", "notion": "notion_api", "coda-mcp": "coda", "gone-provider": "gone-provider"}',
           format('connector_connections keyed %s', keyed);
    SELECT jsonb_object_agg(app_slug, integration_id) INTO keyed FROM composio_connections
    WHERE user_id = 'macro|keys@example.com';
    ASSERT keyed = '{"slack": "slack", "metaads": "meta_ads", "google_drive": "google", "googledocs": "google"}',
           format('composio_connections keyed %s', keyed);
    SELECT jsonb_object_agg(app_slug, integration_id) INTO keyed FROM pipedream_mcp_connections
    WHERE user_id = 'macro|keys@example.com';
    ASSERT keyed = '{"slack_v2": "slack", "linear": "linear", "google_drive": "google", "microsoft_excel": "microsoft", "meta_ads": "meta_ads"}',
           format('pipedream_mcp_connections keyed %s', keyed);

    ASSERT EXISTS (SELECT 1 FROM integration_apps WHERE id = 'gone-provider'
                   AND name = 'Gone Provider' AND set_by = 'migration:catalog_drop_products');
    ASSERT EXISTS (SELECT 1 FROM integration_apps WHERE id = 'put_by_old_code'
                   AND set_by = 'migration:catalog_drop_products');
    ASSERT (SELECT count(*) FROM integration_catalog_history
            WHERE kind = 'app' AND set_by = 'migration:catalog_drop_products'
              AND integration_id IN ('gone-provider', 'put_by_old_code')) = 2;
    ASSERT NOT EXISTS (SELECT 1 FROM integration_apps WHERE id IN (SELECT product FROM legacy_product_source_apps)),
           'a product got an app';

    ASSERT (SELECT count(*) FROM information_schema.columns
            WHERE column_name = 'integration_id' AND is_nullable = 'NO'
              AND table_name IN ('connector_connections', 'connector_grants', 'composio_connections',
                                 'nango_connections', 'pipedream_mcp_connections')) = 5,
           'a store''s integration_id is nullable';
    ASSERT EXISTS (SELECT 1 FROM pg_constraint
                   WHERE conname = 'integration_sources_integration_id_fkey' AND convalidated
                     AND confrelid = 'integration_apps'::regclass);
    ASSERT EXISTS (SELECT 1 FROM pg_constraint
                   WHERE conname = 'integration_sources_no_part_of' AND convalidated);
END $$;
