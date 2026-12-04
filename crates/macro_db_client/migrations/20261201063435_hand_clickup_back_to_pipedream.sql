-- Hand ClickUp back to Pipedream. The 2026-10-26 seed overlaid it onto
-- ClickUp's own MCP server, but the ClickUp importer reads ClickUp's REST API
-- through the user's Pipedream grant, and an overlaid app's Pipedream grant
-- is ignored (see 20261025185037_create_mcp_overlays.sql: never overlay an app
-- whose Pipedream grant backs a reader). Deleting the row makes new ClickUp
-- connections go through Pipedream and existing Pipedream ones count again.
-- A native sign-in already stored for ClickUp's server stays as it is: with
-- no overlay at its URL it is a server added by URL, which keeps its grant
-- and tools.
DELETE FROM mcp_overlays WHERE app_slug = 'clickup';
