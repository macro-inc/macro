-- After catalog_drop_products' down migration: the product rows are back as
-- they were, the restore recorded; the constraints, the legacy table and
-- the apps it added are gone; connections are keyed as
-- connection_stores_keyed_by_integration keyed them (NULL for a product or
-- a key nothing names), nullable, and all still there.
DO $$
DECLARE
    keyed jsonb;
BEGIN
    ASSERT (SELECT count(*) FROM integration_sources WHERE part_of IS NOT NULL) = 9;
    ASSERT EXISTS (SELECT 1 FROM integration_sources WHERE integration_id = 'google_drive'
                   AND source = 'macro_connect' AND source_app = 'google/drive'
                   AND part_of = 'google' AND status = 'healthy');
    ASSERT EXISTS (SELECT 1 FROM integration_sources WHERE integration_id = 'google_docs'
                   AND source = 'composio' AND source_app = 'googledocs' AND status = 'deprecating');
    ASSERT (SELECT count(*) FROM integration_catalog_history
            WHERE set_by = 'migration:catalog_drop_products.down' AND kind = 'integration')
           = (SELECT count(DISTINCT (integration_id, source)) FROM integration_catalog_history
              WHERE set_by = 'migration:catalog_drop_products' AND kind = 'integration');
    ASSERT to_regclass('legacy_product_source_apps') IS NULL;
    ASSERT NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname IN
                       ('integration_sources_integration_id_fkey', 'integration_sources_no_part_of'));
    ASSERT NOT EXISTS (SELECT 1 FROM integration_apps WHERE set_by = 'migration:catalog_drop_products');
    ASSERT NOT EXISTS (SELECT 1 FROM integration_catalog_history
                       WHERE kind = 'app' AND set_by = 'migration:catalog_drop_products');

    SELECT jsonb_object_agg(provider_id, integration_id) INTO keyed FROM connector_connections
    WHERE user_id = 'macro|keys@example.com';
    ASSERT keyed = '{"google": "google", "notion": "notion_api", "coda-mcp": "coda", "gone-provider": null}',
           format('connector_connections keyed %s', keyed);
    SELECT jsonb_object_agg(app_slug, integration_id) INTO keyed FROM composio_connections
    WHERE user_id = 'macro|keys@example.com';
    ASSERT keyed = '{"slack": "slack", "metaads": "meta_ads", "google_drive": null, "googledocs": null}',
           format('composio_connections keyed %s', keyed);
    SELECT jsonb_object_agg(app_slug, integration_id) INTO keyed FROM pipedream_mcp_connections
    WHERE user_id = 'macro|keys@example.com';
    ASSERT keyed = '{"slack_v2": "slack", "linear": "linear", "google_drive": null, "microsoft_excel": null, "meta_ads": "meta_ads"}',
           format('pipedream_mcp_connections keyed %s', keyed);
    ASSERT NOT EXISTS (SELECT 1 FROM information_schema.columns
                       WHERE column_name = 'integration_id' AND is_nullable = 'NO'
                         AND table_name IN ('connector_connections', 'connector_grants',
                                            'composio_connections', 'nango_connections',
                                            'pipedream_mcp_connections'));
END $$;
