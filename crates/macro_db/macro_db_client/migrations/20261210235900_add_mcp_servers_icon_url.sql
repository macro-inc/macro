-- The icon a server added by URL names in its MCP `serverInfo`, recorded the
-- first time Macro dials it, so its connector shows the server's own icon.
-- Nullable with no default: a metadata-only change, no table rewrite.

SET LOCAL lock_timeout = '5s';

ALTER TABLE mcp_servers ADD COLUMN icon_url TEXT;
