-- Hand Asana back to Pipedream. The reviewed Asana import reads Asana's REST
-- API through the user's Pipedream connection, and an overlaid app gives no
-- API access (its connection is the vendor's MCP server, which serves tools,
-- not the REST API). Deleting the row makes new Asana connections Pipedream
-- connections and makes existing Pipedream Asana connections count again.
-- Asana connections made through its native MCP server stop counting: those
-- users connect Asana again once.
DELETE FROM mcp_overlays WHERE app_slug = 'asana';
