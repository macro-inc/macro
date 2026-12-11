-- After connection_stores_keyed_by_integration: every connection names its
-- integration, or NULL for a product or a key no catalog row names; every
-- integration_id references integration_apps; the integration put since the
-- split is named, recorded.
DO $$
DECLARE
    keyed jsonb;
BEGIN
    ASSERT EXISTS (SELECT 1 FROM integration_apps
                   WHERE id = 'put_since_split' AND name = 'Put Since Split'),
           'an integration put since the split has no integration_apps row';
    ASSERT EXISTS (SELECT 1 FROM integration_catalog_history
                   WHERE kind = 'app' AND integration_id = 'put_since_split'
                     AND set_by = 'migration:connection_stores_keyed_by_integration'),
           'the added integration_apps row is not recorded';
    ASSERT NOT EXISTS (SELECT 1 FROM integration_apps WHERE id = 'google_drive'),
           'a product got an integration_apps row';

    SELECT jsonb_object_agg(provider_id, integration_id) INTO keyed FROM connector_connections
    WHERE user_id = 'macro|keys@example.com';
    ASSERT keyed = '{"google": "google", "notion": "notion_api", "coda-mcp": "coda", "gone-provider": null}',
           format('connector_connections keyed %s', keyed);
    SELECT jsonb_object_agg(provider_id, integration_id) INTO keyed FROM connector_grants
    WHERE user_id = 'macro|keys@example.com';
    ASSERT keyed = '{"google": "google", "notion": "notion_api", "coda-mcp": "coda", "gone-provider": null}',
           format('connector_grants keyed %s', keyed);
    SELECT jsonb_object_agg(app_slug, integration_id) INTO keyed FROM composio_connections
    WHERE user_id = 'macro|keys@example.com';
    ASSERT keyed = '{"slack": "slack", "metaads": "meta_ads", "google_drive": null}',
           format('composio_connections keyed %s', keyed);
    SELECT jsonb_object_agg(app_slug, integration_id) INTO keyed FROM nango_connections
    WHERE user_id = 'macro|keys@example.com';
    ASSERT keyed = '{"slack": "slack", "put_since_split": "put_since_split"}',
           format('nango_connections keyed %s', keyed);
    SELECT jsonb_object_agg(app_slug, integration_id) INTO keyed FROM pipedream_mcp_connections
    WHERE user_id = 'macro|keys@example.com';
    ASSERT keyed = '{"slack_v2": "slack", "linear": "linear", "google_drive": null, "meta_ads": "meta_ads"}',
           format('pipedream_mcp_connections keyed %s', keyed);
    ASSERT (SELECT integration_id FROM github_links WHERE macro_id = 'macro|keys@example.com') = 'github';

    -- Every new key references integration_apps, validated.
    ASSERT (SELECT count(*) FROM pg_constraint
            WHERE contype = 'f' AND convalidated
              AND confrelid = 'integration_apps'::regclass
              AND conrelid IN ('connector_connections'::regclass, 'connector_grants'::regclass,
                               'composio_connections'::regclass, 'nango_connections'::regclass,
                               'pipedream_mcp_connections'::regclass, 'github_links'::regclass,
                               'mcp_overlays'::regclass)) = 7,
           'a store has no validated foreign key to integration_apps';
END $$;
