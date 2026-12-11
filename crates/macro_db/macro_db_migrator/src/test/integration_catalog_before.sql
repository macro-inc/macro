-- Production-shaped connections, before the catalog tables exist (the live
-- vendor servers come from their own migrations): 50,000 servers in
-- mcp_servers (some at vendor-server URLs, the rest added by URL), about
-- 100,000 Pipedream connections over about 600 apps (some vendor servers,
-- `slack` and `slack_v2`, many outside Pipedream's snapshot, a few old
-- `connect` ones), connections at the connector (registry providers, an
-- API-only one, one gone from the registry), Nango and Composio (some to
-- apps no list knows), and agents pinned to Connect provider ids.
INSERT INTO macro_user (id, username, email, stripe_customer_id)
SELECT ('00000000-0000-7000-8000-' || lpad(to_hex(n), 12, '0'))::uuid, 'user' || n,
       'user' || n || '@example.com', 'cus_' || n
FROM generate_series(1, 20000) AS n;

INSERT INTO "User" (id, email, macro_user_id)
SELECT 'macro|user' || n || '@example.com', 'user' || n || '@example.com',
       ('00000000-0000-7000-8000-' || lpad(to_hex(n), 12, '0'))::uuid
FROM generate_series(1, 20000) AS n;

INSERT INTO mcp_servers (user_id, url, server_name)
SELECT 'macro|user' || (1 + n % 20000) || '@example.com',
       CASE WHEN n % 4 = 0
            THEN (SELECT server_url FROM mcp_overlays ORDER BY app_slug OFFSET (n / 4) % 400 LIMIT 1)
            ELSE 'https://mcp.example' || n || '.com/mcp' END,
       'server ' || n
FROM generate_series(1, 50000) AS n
ON CONFLICT DO NOTHING;

INSERT INTO pipedream_mcp_connections (user_id, app_slug, server_name, account_id, provider)
SELECT 'macro|user' || (1 + (slugs.n * 37 + k * 211) % 20000) || '@example.com', slugs.slug, slugs.slug,
       'apn_' || slugs.n || '_' || k,
       CASE WHEN (slugs.n + k) % 50 = 0 THEN 'connect' ELSE 'pipedream' END
FROM (
    SELECT slug, row_number() OVER (ORDER BY slug) AS n
    FROM (
        (SELECT app_slug AS slug FROM mcp_overlays WHERE app_slug <> 'github' ORDER BY app_slug LIMIT 40)
        UNION ALL
        SELECT unnest(ARRAY['slack', 'slack_v2', 'google_drive', 'google_sheets', 'gmail', 'hubspot',
                            'jira', 'confluence', 'granola', 'asana', 'clickup', 'attio'])
        UNION ALL
        SELECT 'held_outside_snapshot_' || n FROM generate_series(1, 548) AS n
    ) AS listed
) AS slugs
CROSS JOIN LATERAL generate_series(1, 170) AS k
ON CONFLICT DO NOTHING;

INSERT INTO connector_connections (user_id, provider_id, server_name, grant_id)
SELECT 'macro|user' || n || '@example.com',
       (ARRAY['google', 'linear', 'notion-mcp', 'notion', 'coda-mcp', 'slack', 'google-drive',
              'provider_gone_from_registry'])[1 + n % 8],
       'server', 'grant_' || n
FROM generate_series(1, 4000) AS n;

INSERT INTO nango_connections (user_id, app_slug, server_name, integration_key, connection_id)
SELECT 'macro|user' || n || '@example.com',
       (ARRAY['hubspot', 'microsoft_teams', 'slack', 'gmail', 'nango_only_app'])[1 + n % 5],
       'server',
       (ARRAY['hubspot', 'microsoft-teams', 'slack', 'google-mail', 'nango-only-app'])[1 + n % 5],
       'conn_' || n
FROM generate_series(1, 300) AS n;

INSERT INTO composio_connections (user_id, app_slug, server_name, auth_config_id, connected_account_id)
SELECT 'macro|user' || n || '@example.com',
       (ARRAY['google_drive', 'linear', 'composio_only_app', 'slack_v2'])[1 + n % 4],
       'server', 'ac_' || n, 'ca_' || n
FROM generate_series(1, 120) AS n;

-- Agents: pinned to `coda-mcp` (re-pinned to `coda`), to both `notion-mcp`
-- and `notion` (the old pin goes), and to `linear` (unchanged).
INSERT INTO bots (id, kind, name, handle, owner_user_id)
SELECT ('00000000-0000-7000-9000-' || lpad(to_hex(n), 12, '0'))::uuid, 'owned', 'agent ' || n,
       'agent-' || n, 'macro|user' || n || '@example.com'
FROM generate_series(1, 3) AS n;

INSERT INTO agent_mcp_servers (bot_id, app_slug, server_name) VALUES
    ('00000000-0000-7000-9000-000000000001', 'coda-mcp', 'Coda'),
    ('00000000-0000-7000-9000-000000000001', 'linear', 'Linear'),
    ('00000000-0000-7000-9000-000000000002', 'notion-mcp', 'Notion'),
    ('00000000-0000-7000-9000-000000000002', 'notion', 'Notion'),
    ('00000000-0000-7000-9000-000000000003', 'notion-mcp', 'Notion');

ANALYZE;
