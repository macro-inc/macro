-- Undoes catalog_drop_products: the product rows it deleted come back from
-- their history (unless their source app or serving slot has been taken
-- since), recorded; integration_sources loses its foreign key and its
-- part_of check; the stores' integration_id is nullable again, and a
-- connection under a product's key, or a key nothing names, has NULL there
-- again, as connection_stores_keyed_by_integration left it; the apps this
-- added go with their history, and the legacy table and the trigger's
-- fallback go.

SET LOCAL lock_timeout = '5s';
-- part_of's foreign key is checked per statement here, so the tables can
-- be altered after the rows change.
SET CONSTRAINTS integration_sources_part_of_source_fkey IMMEDIATE;

ALTER TABLE integration_sources DROP CONSTRAINT integration_sources_integration_id_fkey;
ALTER TABLE integration_sources DROP CONSTRAINT integration_sources_no_part_of;

WITH
deleted AS (
    SELECT DISTINCT ON (history.integration_id, history.source) history.before
    FROM integration_catalog_history AS history
    WHERE history.set_by = 'migration:catalog_drop_products'
      AND history.kind = 'integration'
      AND history.after IS NULL
    ORDER BY history.integration_id, history.source, history.id DESC
),
restored AS (
    INSERT INTO integration_sources
        (integration_id, source, source_app, status, user_copy, part_of, endpoints,
         status_since, status_set_by)
    SELECT row.integration_id, row.source, row.source_app, row.status, row.user_copy,
           row.part_of, row.endpoints, row.status_since, row.status_set_by
    FROM deleted, jsonb_populate_record(NULL::integration_sources, deleted.before) AS row
    ON CONFLICT DO NOTHING
    RETURNING integration_id, source, to_jsonb(integration_sources) AS after
)
INSERT INTO integration_catalog_history (set_by, reason, kind, integration_id, source, after)
SELECT 'migration:catalog_drop_products.down', 'Reverted catalog_drop_products',
       'integration', integration_id, source, after
FROM restored;

-- connection_stores_keyed_by_integration's function.
CREATE OR REPLACE FUNCTION connection_integration_id(source text, key text, key_is text)
RETURNS text
LANGUAGE sql
STABLE
AS $$
    SELECT app.id
    FROM integration_apps AS app
    WHERE app.id = CASE key_is
        WHEN 'integration' THEN coalesce(
            (SELECT named.id FROM integration_apps AS named WHERE named.id = key),
            (SELECT row.integration_id FROM integration_sources AS row
             WHERE row.source = connection_integration_id.source AND row.source_app = key))
        WHEN 'source_app' THEN coalesce(
            (SELECT row.integration_id FROM integration_sources AS row
             WHERE row.source = connection_integration_id.source AND row.source_app = key),
            key)
        WHEN 'source_app_only' THEN
            (SELECT row.integration_id FROM integration_sources AS row
             WHERE row.source = connection_integration_id.source AND row.source_app = key)
    END
$$;

COMMENT ON FUNCTION connection_integration_id(text, text, text) IS
    'The integration_apps id a connection keyed `key` on `source` is to; NULL for a product or an unknown key.';

DROP TABLE legacy_product_source_apps;

ALTER TABLE connector_connections ALTER COLUMN integration_id DROP NOT NULL;
ALTER TABLE connector_grants ALTER COLUMN integration_id DROP NOT NULL;
ALTER TABLE composio_connections ALTER COLUMN integration_id DROP NOT NULL;
ALTER TABLE nango_connections ALTER COLUMN integration_id DROP NOT NULL;
ALTER TABLE pipedream_mcp_connections ALTER COLUMN integration_id DROP NOT NULL;

-- The apps this added are named by no connection while they go.
CREATE TEMPORARY TABLE dropped_app ON COMMIT DROP AS
SELECT id FROM integration_apps WHERE set_by = 'migration:catalog_drop_products';

UPDATE connector_connections SET integration_id = NULL
WHERE integration_id IN (SELECT id FROM dropped_app);
UPDATE connector_grants SET integration_id = NULL
WHERE integration_id IN (SELECT id FROM dropped_app);
UPDATE composio_connections SET integration_id = NULL
WHERE integration_id IN (SELECT id FROM dropped_app);
UPDATE nango_connections SET integration_id = NULL
WHERE integration_id IN (SELECT id FROM dropped_app);
UPDATE pipedream_mcp_connections SET integration_id = NULL
WHERE integration_id IN (SELECT id FROM dropped_app);

DELETE FROM integration_catalog_history
WHERE kind = 'app' AND set_by = 'migration:catalog_drop_products';
DELETE FROM integration_apps WHERE id IN (SELECT id FROM dropped_app);

-- Each connection named as connection_stores_keyed_by_integration names it.
UPDATE connector_connections
SET integration_id = connection_integration_id('macro_connect', provider_id, 'source_app_only')
WHERE integration_id IS DISTINCT FROM connection_integration_id('macro_connect', provider_id, 'source_app_only');
UPDATE connector_grants
SET integration_id = connection_integration_id('macro_connect', provider_id, 'source_app_only')
WHERE integration_id IS DISTINCT FROM connection_integration_id('macro_connect', provider_id, 'source_app_only');
UPDATE composio_connections
SET integration_id = connection_integration_id('composio', app_slug, 'integration')
WHERE integration_id IS DISTINCT FROM connection_integration_id('composio', app_slug, 'integration');
UPDATE nango_connections
SET integration_id = connection_integration_id('nango', app_slug, 'integration')
WHERE integration_id IS DISTINCT FROM connection_integration_id('nango', app_slug, 'integration');
UPDATE pipedream_mcp_connections
SET integration_id = connection_integration_id('pipedream', app_slug, 'source_app')
WHERE integration_id IS DISTINCT FROM connection_integration_id('pipedream', app_slug, 'source_app');
