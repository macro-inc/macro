-- Before catalog_drop_products, over connection_keys_before.sql's
-- connections as connection_stores_keyed_by_integration keyed them: more
-- connections to products (a Composio toolkit slug older code stored,
-- another Pipedream product), and an integration put on a source through
-- the view `integrations`, as code from before the split writes, which has
-- no integration_apps row.
INSERT INTO composio_connections (user_id, app_slug, server_name, auth_config_id, connected_account_id)
VALUES ('macro|keys@example.com', 'googledocs', 'Google Docs', 'ac_8', 'ca_8');
INSERT INTO pipedream_mcp_connections (user_id, app_slug, server_name, account_id, provider)
VALUES ('macro|keys@example.com', 'microsoft_excel', 'Excel', 'apn_5', 'pipedream');

INSERT INTO integrations (integration_id, source, source_app, status, part_of, status_set_by)
VALUES ('put_by_old_code', 'nango', 'put-by-old-code', 'deprecating', NULL, 'operator@test');

DO $$
BEGIN
    ASSERT (SELECT count(*) FROM integration_sources WHERE part_of IS NOT NULL) = 9,
        (SELECT string_agg(integration_id || '@' || source, ',') FROM integration_sources WHERE part_of IS NOT NULL);
    ASSERT (SELECT count(*) FROM composio_connections WHERE integration_id IS NULL AND user_id = 'macro|keys@example.com') = 2,
        (SELECT jsonb_object_agg(app_slug, integration_id)::text FROM composio_connections);
    ASSERT (SELECT count(*) FROM pipedream_mcp_connections WHERE integration_id IS NULL AND user_id = 'macro|keys@example.com') = 2,
        (SELECT jsonb_object_agg(app_slug, integration_id)::text FROM pipedream_mcp_connections);
END $$;
