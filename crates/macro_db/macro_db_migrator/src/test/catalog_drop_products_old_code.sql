-- What code from before catalog_drop_products writes, as it writes it (the
-- sources' repositories, and the catalog through the view `integrations` as
-- code from before the split does): each statement works and the trigger
-- names the integration, a product's key its integration. A catalog row
-- that is part of another, or whose integration has no app, is refused.
-- Run in a transaction the test rolls back.
DO $$
BEGIN
    -- source_composio ComposioRepo::upsert, prod's older code storing a
    -- product's toolkit slug, and today's storing a product id.
    INSERT INTO composio_connections
        (user_id, app_slug, server_name, auth_config_id, connected_account_id, enabled)
    VALUES ('macro|keys@example.com', 'googlesheets', 'Google Sheets', 'ac_9', 'ca_9', TRUE)
    ON CONFLICT (user_id, app_slug) DO UPDATE
    SET auth_config_id = EXCLUDED.auth_config_id,
        connected_account_id = EXCLUDED.connected_account_id,
        enabled = TRUE,
        updated_at = NOW();
    ASSERT (SELECT integration_id FROM composio_connections WHERE app_slug = 'googlesheets'
            AND user_id = 'macro|keys@example.com') = 'google';
    INSERT INTO composio_connections
        (user_id, app_slug, server_name, auth_config_id, connected_account_id, enabled)
    VALUES ('macro|keys@example.com', 'google_sheets', 'Google Sheets', 'ac_10', 'ca_10', TRUE);
    ASSERT (SELECT integration_id FROM composio_connections WHERE app_slug = 'google_sheets'
            AND user_id = 'macro|keys@example.com') = 'google';

    -- source_macro_connect GrantsRepo::put and ConnectionsRepo::put.
    INSERT INTO connector_grants
        (grant_id, user_id, provider_id, refresh_token_ciphertext, kms_key_id, encryption_version)
    VALUES ('grant-microsoft', 'macro|keys@example.com', 'microsoft', '\x00', 'key', 1)
    ON CONFLICT (grant_id) DO UPDATE
    SET provider_id = EXCLUDED.provider_id, updated_at = NOW()
    WHERE connector_grants.user_id = EXCLUDED.user_id;
    INSERT INTO connector_connections (user_id, provider_id, server_name, grant_id, enabled)
    VALUES ('macro|keys@example.com', 'microsoft', 'Microsoft', 'grant-microsoft', TRUE)
    ON CONFLICT (user_id, provider_id) DO UPDATE
    SET grant_id = EXCLUDED.grant_id, enabled = TRUE, updated_at = NOW();
    ASSERT (SELECT integration_id FROM connector_connections WHERE provider_id = 'microsoft'
            AND user_id = 'macro|keys@example.com') = 'microsoft';

    -- source_pipedream PipedreamRepo: enable, rename and delete.
    UPDATE pipedream_mcp_connections SET enabled = FALSE, updated_at = NOW()
    WHERE user_id = 'macro|keys@example.com' AND app_slug = ANY(ARRAY['google_drive']) AND provider = 'pipedream';
    UPDATE pipedream_mcp_connections SET server_name = 'Drive', updated_at = NOW()
    WHERE user_id = 'macro|keys@example.com' AND app_slug = ANY(ARRAY['google_drive']) AND provider = 'pipedream';
    ASSERT (SELECT integration_id FROM pipedream_mcp_connections WHERE app_slug = 'google_drive'
            AND user_id = 'macro|keys@example.com') = 'google';
    DELETE FROM pipedream_mcp_connections
    WHERE user_id = 'macro|keys@example.com' AND app_slug = ANY(ARRAY['microsoft_excel']) AND provider = 'pipedream';

    -- The catalog through the view: reads part_of, upserts a row.
    PERFORM integration_id, source, source_app, status::text, user_copy, part_of, endpoints,
            status_since, status_set_by
    FROM integrations ORDER BY integration_id, source;
    INSERT INTO integrations
        (integration_id, source, source_app, status, user_copy, part_of, endpoints, status_set_by)
    VALUES ('slack', 'composio', 'slackbot', 'deprecating', 'Reconnect Slack.', NULL, '{}', 'operator@test')
    ON CONFLICT (integration_id, source) DO UPDATE SET
        user_copy = EXCLUDED.user_copy, part_of = EXCLUDED.part_of;
    ASSERT (SELECT user_copy FROM integration_sources
            WHERE integration_id = 'slack' AND source = 'composio') = 'Reconnect Slack.';

    BEGIN
        INSERT INTO integrations
            (integration_id, source, source_app, status, part_of, status_set_by)
        VALUES ('google_drive', 'macro_connect', 'google/drive', 'deprecated', 'google', 'operator@test');
        ASSERT false, 'a product row was stored';
    EXCEPTION WHEN check_violation THEN
        NULL;
    END;
    BEGIN
        INSERT INTO integrations (integration_id, source, source_app, status, status_set_by)
        VALUES ('no_app_yet', 'nango', 'no-app-yet', 'deprecating', 'operator@test');
        ASSERT false, 'a row with no app was stored';
    EXCEPTION WHEN foreign_key_violation THEN
        NULL;
    END;
END $$;
