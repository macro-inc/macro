-- Undoes connection_stores_keyed_by_integration: the stores lose
-- integration_id and its trigger, mcp_overlays its foreign key, and the
-- integration_apps rows it added go with their history.

SET LOCAL lock_timeout = '5s';

ALTER TABLE mcp_overlays DROP CONSTRAINT mcp_overlays_app_slug_fkey;
ALTER TABLE github_links DROP COLUMN integration_id;

DROP TRIGGER pipedream_mcp_connections_integration_id ON pipedream_mcp_connections;
ALTER TABLE pipedream_mcp_connections DROP COLUMN integration_id;
DROP TRIGGER nango_connections_integration_id ON nango_connections;
ALTER TABLE nango_connections DROP COLUMN integration_id;
DROP TRIGGER composio_connections_integration_id ON composio_connections;
ALTER TABLE composio_connections DROP COLUMN integration_id;
DROP TRIGGER connector_grants_integration_id ON connector_grants;
ALTER TABLE connector_grants DROP COLUMN integration_id;
DROP TRIGGER connector_connections_integration_id ON connector_connections;
ALTER TABLE connector_connections DROP COLUMN integration_id;

DROP FUNCTION set_connection_integration_id();
DROP FUNCTION connection_integration_id(text, text, text);

DELETE FROM integration_catalog_history
WHERE kind = 'app' AND set_by = 'migration:connection_stores_keyed_by_integration';
DELETE FROM integration_apps
WHERE set_by = 'migration:connection_stores_keyed_by_integration';
