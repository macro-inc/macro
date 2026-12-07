-- Serve Notion and Linear through their vendors' own MCP servers while
-- Pipedream cannot. Both servers take Macro's client by dynamic client
-- registration (checked 2026-12-07); Linear's scopes are set in the native
-- provider registry.
--
-- What changes for users: a native connection at either URL, including one
-- already added by URL, now counts as the catalog app. Pipedream connections
-- for these slugs stop counting, so those users connect once more through the
-- vendor's sign-in.
--
-- This knowingly breaks the rule in 20261025185037_create_mcp_overlays.sql:
-- the Notion and Linear imports read the API grant, which an overlaid app
-- does not provide, so those imports are unavailable until the rows are
-- deleted. Deleting them hands both apps back to Pipedream.
INSERT INTO mcp_overlays (app_slug, server_url) VALUES
    ('notion', 'https://mcp.notion.com/mcp'),
    ('linear', 'https://mcp.linear.app/mcp')
ON CONFLICT (app_slug) DO UPDATE SET server_url = EXCLUDED.server_url;
