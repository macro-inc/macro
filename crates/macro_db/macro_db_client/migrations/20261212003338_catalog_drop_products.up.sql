-- The catalog has no products: an integration is one thing a user connects,
-- and Connect's products (google_drive, microsoft_excel, ...: rows `part_of`
-- google or microsoft) and the same ids on other sources are gone.
--
-- - integration_sources: every row of a legacy product id goes, on every
--   source (Connect's products; Composio's Google Docs, Drive and Sheets,
--   deprecating; Pipedream's, deprecated), each recorded in
--   integration_catalog_history (after NULL), which the down migration puts
--   back from. `part_of` stays as a column, since the view `integrations`
--   and code from before the split read it, but must be NULL. Every
--   integration_id references integration_apps.
-- - legacy_product_source_apps: what each deleted row's source app and
--   product id were the integration of (google, microsoft), for connections
--   still stored under them. Kept as long as such connections may be.
-- - connection_integration_id (the stores' trigger) falls back to it, so a
--   connection under a product's key is the product's integration's, also
--   when code from before this writes one. Pipedream's and Composio's
--   connections to products (Pipedream: must reconnect) are re-keyed so.
--   A connection whose key nothing in the catalog names (a provider since
--   gone) gets an integration_apps row of its own, named by its key and
--   recorded, so none is unnamed; such a connection still counts for
--   nothing. Then every store's integration_id is NOT NULL.
--
-- Safe with the code already running, before the split included: it reads
-- and writes no product row now (P3 re-keyed what pinned or required one),
-- a connection with no row of its own counts as before (not at all, or
-- must reconnect), and its writes still get integration_id from the
-- trigger. A catalog write naming a product is refused. The tables are
-- small (thousands of rows at most); only the catalog routes write the
-- catalog.

SET LOCAL lock_timeout = '5s';
-- part_of's foreign key is checked per statement here, so the tables can
-- be altered after the rows change.
SET CONSTRAINTS integration_sources_part_of_source_fkey IMMEDIATE;

CREATE TABLE legacy_product_source_apps (
    -- The source the deleted row was on.
    source         text NOT NULL,
    -- Its source app, which connections on that source may still be stored
    -- under.
    source_app     text NOT NULL,
    -- The legacy product id it was the row of.
    product        text NOT NULL,
    -- The integration the product is part of.
    integration_id text NOT NULL REFERENCES integration_apps (id),
    PRIMARY KEY (source, source_app)
);

COMMENT ON TABLE legacy_product_source_apps IS
    'The integration of each source app and product id the catalog once had a product row for; connections stored under one are that integration''s.';

CREATE TEMPORARY TABLE legacy_product (
    product     text PRIMARY KEY,
    integration text NOT NULL
) ON COMMIT DROP;

INSERT INTO legacy_product (product, integration) VALUES
    ('google_docs', 'google'),
    ('google_drive', 'google'),
    ('google_sheets', 'google'),
    ('microsoft_bookings', 'microsoft'),
    ('microsoft_entra-id', 'microsoft'),
    ('microsoft_excel', 'microsoft'),
    ('microsoft_onedrive', 'microsoft'),
    ('microsoft_onenote', 'microsoft'),
    ('microsoft_sharepoint', 'microsoft');

INSERT INTO legacy_product_source_apps (source, source_app, product, integration_id)
SELECT row.source, row.source_app, row.integration_id, legacy.integration
FROM integration_sources AS row
JOIN legacy_product AS legacy ON legacy.product = row.integration_id;

-- P2's function, with the fallback.
CREATE OR REPLACE FUNCTION connection_integration_id(source text, key text, key_is text)
RETURNS text
LANGUAGE sql
STABLE
AS $$
    SELECT coalesce(
        (SELECT app.id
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
         END),
        (SELECT legacy.integration_id
         FROM legacy_product_source_apps AS legacy
         WHERE legacy.source = connection_integration_id.source
           AND (legacy.source_app = key OR (key_is <> 'source_app_only' AND legacy.product = key))
         LIMIT 1))
$$;

COMMENT ON FUNCTION connection_integration_id(text, text, text) IS
    'The integration_apps id a connection keyed `key` on `source` is to (a legacy product''s integration for a product''s key); NULL for an unknown key.';

-- The catalog's products go, recorded.
WITH deleted AS (
    DELETE FROM integration_sources AS row
    USING legacy_product AS legacy
    WHERE legacy.product = row.integration_id
    RETURNING row.integration_id, row.source, to_jsonb(row) AS before
)
INSERT INTO integration_catalog_history (set_by, reason, kind, integration_id, source, before)
SELECT 'migration:catalog_drop_products', 'products are folded into their integrations',
       'integration', integration_id, source, before
FROM deleted;

ALTER TABLE integration_sources
    ADD CONSTRAINT integration_sources_no_part_of CHECK (part_of IS NULL) NOT VALID;
ALTER TABLE integration_sources VALIDATE CONSTRAINT integration_sources_no_part_of;

-- Every connection names its integration. Rows under a product's key take
-- its integration; a key nothing names gets an app of its own.
UPDATE connector_connections
SET integration_id = connection_integration_id('macro_connect', provider_id, 'source_app_only')
WHERE integration_id IS NULL;
UPDATE connector_grants
SET integration_id = connection_integration_id('macro_connect', provider_id, 'source_app_only')
WHERE integration_id IS NULL;
UPDATE composio_connections
SET integration_id = connection_integration_id('composio', app_slug, 'integration')
WHERE integration_id IS NULL;
UPDATE nango_connections
SET integration_id = connection_integration_id('nango', app_slug, 'integration')
WHERE integration_id IS NULL;
UPDATE pipedream_mcp_connections
SET integration_id = connection_integration_id('pipedream', app_slug, 'source_app')
WHERE integration_id IS NULL;

WITH
unnamed AS (
    SELECT provider_id AS id FROM connector_connections WHERE integration_id IS NULL
    UNION SELECT provider_id FROM connector_grants WHERE integration_id IS NULL
    UNION SELECT app_slug FROM composio_connections WHERE integration_id IS NULL
    UNION SELECT app_slug FROM nango_connections WHERE integration_id IS NULL
    UNION SELECT app_slug FROM pipedream_mcp_connections WHERE integration_id IS NULL
),
seeded AS (
    INSERT INTO integration_apps (id, name, set_by)
    SELECT unnamed.id,
           array_to_string(ARRAY(
               SELECT upper(left(word, 1)) || substr(word, 2)
               FROM unnest(regexp_split_to_array(unnamed.id, '[_-]+')) WITH ORDINALITY AS words (word, at)
               WHERE word <> ''
               ORDER BY at), ' '),
           'migration:catalog_drop_products'
    FROM unnamed
    ORDER BY unnamed.id
    ON CONFLICT (id) DO NOTHING
    RETURNING *
)
INSERT INTO integration_catalog_history (set_by, reason, kind, integration_id, after)
SELECT set_by, 'named for connections no catalog row names', 'app', id, to_jsonb(seeded) - 'search'
FROM seeded;

UPDATE connector_connections SET integration_id = provider_id WHERE integration_id IS NULL;
UPDATE connector_grants SET integration_id = provider_id WHERE integration_id IS NULL;
UPDATE composio_connections SET integration_id = app_slug WHERE integration_id IS NULL;
UPDATE nango_connections SET integration_id = app_slug WHERE integration_id IS NULL;
UPDATE pipedream_mcp_connections SET integration_id = app_slug WHERE integration_id IS NULL;

ALTER TABLE connector_connections ALTER COLUMN integration_id SET NOT NULL;
ALTER TABLE connector_grants ALTER COLUMN integration_id SET NOT NULL;
ALTER TABLE composio_connections ALTER COLUMN integration_id SET NOT NULL;
ALTER TABLE nango_connections ALTER COLUMN integration_id SET NOT NULL;
ALTER TABLE pipedream_mcp_connections ALTER COLUMN integration_id SET NOT NULL;

-- Every integration a source row names has an app (one put since the
-- connection stores were keyed), recorded; then the foreign key.
WITH seeded AS (
    INSERT INTO integration_apps (id, name, set_by)
    SELECT DISTINCT row.integration_id,
           array_to_string(ARRAY(
               SELECT upper(left(word, 1)) || substr(word, 2)
               FROM unnest(regexp_split_to_array(row.integration_id, '[_-]+')) WITH ORDINALITY AS words (word, at)
               WHERE word <> ''
               ORDER BY at), ' '),
           'migration:catalog_drop_products'
    FROM integration_sources AS row
    WHERE NOT EXISTS (SELECT 1 FROM integration_apps AS app WHERE app.id = row.integration_id)
    RETURNING *
)
INSERT INTO integration_catalog_history (set_by, reason, kind, integration_id, after)
SELECT set_by, 'named for its catalog rows', 'app', id, to_jsonb(seeded) - 'search'
FROM seeded;

ALTER TABLE integration_sources
    ADD CONSTRAINT integration_sources_integration_id_fkey
        FOREIGN KEY (integration_id) REFERENCES integration_apps (id) NOT VALID;
ALTER TABLE integration_sources VALIDATE CONSTRAINT integration_sources_integration_id_fkey;
