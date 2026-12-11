-- What code from before connection_stores_keyed_by_integration writes, as it
-- writes it (the sources' repositories at the time, and prod's older
-- Composio code storing a toolkit slug): each statement works, and the
-- trigger names the integration. A writer naming a product itself is
-- refused. Run in a transaction the test rolls back.
DO $$
BEGIN
    -- source_macro_connect GrantsRepo::put and ConnectionsRepo::put.
    INSERT INTO connector_grants
        (grant_id, user_id, provider_id, refresh_token_ciphertext, kms_key_id, encryption_version)
    VALUES ('grant-linear', 'macro|keys@example.com', 'linear', '\x00', 'key', 1)
    ON CONFLICT (grant_id) DO UPDATE
    SET provider_id = EXCLUDED.provider_id,
        refresh_token_ciphertext = EXCLUDED.refresh_token_ciphertext,
        status = 'active',
        updated_at = NOW()
    WHERE connector_grants.user_id = EXCLUDED.user_id;
    INSERT INTO connector_connections (user_id, provider_id, server_name, grant_id, enabled)
    VALUES ('macro|keys@example.com', 'linear', 'Linear', 'grant-linear', TRUE)
    ON CONFLICT (user_id, provider_id) DO UPDATE
    SET grant_id = EXCLUDED.grant_id, enabled = TRUE, updated_at = NOW();
    ASSERT (SELECT integration_id FROM connector_grants WHERE grant_id = 'grant-linear') = 'linear';
    ASSERT (SELECT integration_id FROM connector_connections WHERE provider_id = 'linear'
            AND user_id = 'macro|keys@example.com') = 'linear';

    -- A reconnect replacing the grant keeps the key.
    INSERT INTO connector_grants
        (grant_id, user_id, provider_id, refresh_token_ciphertext, kms_key_id, encryption_version)
    VALUES ('grant-notion', 'macro|keys@example.com', 'notion', '\x01', 'key', 1)
    ON CONFLICT (grant_id) DO UPDATE
    SET provider_id = EXCLUDED.provider_id,
        refresh_token_ciphertext = EXCLUDED.refresh_token_ciphertext,
        updated_at = NOW()
    WHERE connector_grants.user_id = EXCLUDED.user_id;
    ASSERT (SELECT integration_id FROM connector_grants WHERE grant_id = 'grant-notion') = 'notion_api';

    -- source_composio ComposioRepo::upsert, today's and prod's older code.
    INSERT INTO composio_connections
        (user_id, app_slug, server_name, auth_config_id, connected_account_id, enabled)
    VALUES ('macro|keys@example.com', 'meta_ads', 'Meta Ads', 'ac_5', 'ca_5', TRUE)
    ON CONFLICT (user_id, app_slug) DO UPDATE
    SET auth_config_id = EXCLUDED.auth_config_id,
        connected_account_id = EXCLUDED.connected_account_id,
        enabled = TRUE,
        updated_at = NOW();
    ASSERT (SELECT integration_id FROM composio_connections WHERE app_slug = 'meta_ads'
            AND user_id = 'macro|keys@example.com') = 'meta_ads';
    INSERT INTO composio_connections
        (user_id, app_slug, server_name, auth_config_id, connected_account_id, enabled)
    VALUES ('macro|keys@example.com', 'googledocs', 'Google Docs', 'ac_6', 'ca_6', TRUE);
    ASSERT (SELECT integration_id FROM composio_connections WHERE app_slug = 'googledocs'
            AND user_id = 'macro|keys@example.com') IS NULL;

    -- source_nango NangoRepo::upsert, and its enable, rename and delete.
    INSERT INTO nango_connections
        (user_id, app_slug, server_name, integration_key, connection_id, enabled)
    VALUES ('macro|keys@example.com', 'microsoft_teams', 'Teams', 'microsoft-teams', 'conn_3', TRUE)
    ON CONFLICT (user_id, app_slug) DO UPDATE
    SET integration_key = EXCLUDED.integration_key,
        connection_id = EXCLUDED.connection_id,
        enabled = TRUE,
        updated_at = NOW();
    ASSERT (SELECT integration_id FROM nango_connections WHERE app_slug = 'microsoft_teams'
            AND user_id = 'macro|keys@example.com') = 'microsoft_teams';
    UPDATE nango_connections SET enabled = FALSE, updated_at = NOW()
    WHERE user_id = 'macro|keys@example.com' AND app_slug = ANY(ARRAY['microsoft_teams']);
    UPDATE nango_connections SET server_name = 'Teams (work)', updated_at = NOW()
    WHERE user_id = 'macro|keys@example.com' AND app_slug = ANY(ARRAY['microsoft_teams']);
    ASSERT (SELECT integration_id FROM nango_connections WHERE app_slug = 'microsoft_teams'
            AND user_id = 'macro|keys@example.com') = 'microsoft_teams';
    DELETE FROM nango_connections
    WHERE user_id = 'macro|keys@example.com' AND app_slug = ANY(ARRAY['microsoft_teams']);

    -- source_pipedream PipedreamRepo: enable and delete (nothing inserts).
    UPDATE pipedream_mcp_connections SET enabled = FALSE, updated_at = NOW()
    WHERE user_id = 'macro|keys@example.com' AND app_slug = ANY(ARRAY['slack_v2']) AND provider = 'pipedream';
    ASSERT (SELECT integration_id FROM pipedream_mcp_connections WHERE app_slug = 'slack_v2'
            AND user_id = 'macro|keys@example.com') = 'slack';
    DELETE FROM pipedream_mcp_connections
    WHERE user_id = 'macro|keys@example.com' AND app_slug = ANY(ARRAY['linear']) AND provider = 'pipedream';

    -- Linking GitHub.
    INSERT INTO github_links (id, macro_id, fusionauth_user_id, github_username, github_user_id)
    VALUES ('019a0000-0000-7000-8000-0000000000ad', 'macro|keys@example.com',
            '019a0000-0000-7000-8000-0000000000ae', 'hubot', '67890');
    ASSERT (SELECT integration_id FROM github_links WHERE github_user_id = '67890') = 'github';

    -- A writer naming a product is refused.
    BEGIN
        INSERT INTO composio_connections
            (user_id, app_slug, server_name, auth_config_id, connected_account_id, integration_id)
        VALUES ('macro|keys@example.com', 'googlesheets', 'Sheets', 'ac_7', 'ca_7', 'google_sheets');
        ASSERT false, 'a connection to a product was stored';
    EXCEPTION WHEN foreign_key_violation THEN
        NULL;
    END;
END $$;
