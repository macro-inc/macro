-- Hand Attio back to Pipedream. Attio was overlaid by its own MCP server
-- (2026-10-26 seed), which counted the native connection and gave Attio no
-- API surface. Macro's Attio CRM import reads Attio's documented REST v2 API
-- through Pipedream's `attio` app and its Connect proxy, as the HubSpot
-- import reads HubSpot's. Deleting the row makes Pipedream count for Attio
-- again: existing native Attio connections stop counting, and users connect
-- Attio again through Pipedream.
DELETE FROM mcp_overlays WHERE app_slug = 'attio';
