-- AES-256-GCM encrypted static API-key / Bearer-token credentials for custom
-- MCP servers that do not use OAuth. Nullable with no default: a metadata-only
-- DDL change with no table rewrite, and safe alongside deployed code.

SET LOCAL lock_timeout = '5s';

ALTER TABLE mcp_servers ADD COLUMN static_auth BYTEA;
