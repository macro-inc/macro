SET LOCAL lock_timeout = '5s';

ALTER TABLE mcp_servers DROP COLUMN IF EXISTS static_auth;
