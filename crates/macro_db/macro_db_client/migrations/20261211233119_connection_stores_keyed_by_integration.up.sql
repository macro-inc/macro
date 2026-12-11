-- Every per-source connection store names the integration a connection is
-- to, as an id integration_apps holds, so none can hold a Connect product
-- (google_drive, microsoft_excel, ...): those have no integration_apps row.
--
-- The stores keep their own keys (a Connect provider id, a Pipedream slug,
-- Composio's and Nango's app slug) and gain `integration_id`, referencing
-- integration_apps. It is nullable for now and filled by a trigger from the
-- key whenever a writer leaves it out, so the code already running on dev
-- and prod keeps inserting unchanged. A connection whose key names a
-- product, or nothing in the catalog, gets NULL: the contract migration
-- re-keys or drops those rows and makes the column NOT NULL.
--
-- Native connections: the GitHub account link is GitHub's (a constant
-- column), and the built-in vendor servers are named by mcp_overlays, whose
-- app_slug now references integration_apps. Servers users add by URL
-- (mcp_servers rows at no overlay address) have no catalog integration and
-- stay as they are.
--
-- The tables are small (thousands of rows at most); each ALTER holds its
-- lock briefly.

SET LOCAL lock_timeout = '5s';

-- Every integration a source row names gets an integration_apps row unless
-- it is a product, as the split did, for rows put since.
WITH
listed AS (
    SELECT DISTINCT row.integration_id AS id
    FROM integration_sources AS row
    WHERE NOT EXISTS (
            SELECT 1 FROM integration_sources AS product
            WHERE product.integration_id = row.integration_id AND product.part_of IS NOT NULL)
      AND NOT EXISTS (SELECT 1 FROM integration_apps AS app WHERE app.id = row.integration_id)
),
seeded AS (
    INSERT INTO integration_apps (id, name, set_by)
    SELECT listed.id,
           array_to_string(ARRAY(
               SELECT upper(left(word, 1)) || substr(word, 2)
               FROM unnest(regexp_split_to_array(listed.id, '[_-]+')) WITH ORDINALITY AS words (word, at)
               WHERE word <> ''
               ORDER BY at), ' '),
           'migration:connection_stores_keyed_by_integration'
    FROM listed
    ORDER BY listed.id
    RETURNING *
)
INSERT INTO integration_catalog_history (set_by, reason, kind, integration_id, after)
SELECT set_by, 'named for the connections keyed by it', 'app', id, to_jsonb(seeded) - 'search'
FROM seeded;

-- The integration a connection keyed `key` on `source` is to, or NULL when
-- it is a product or unknown. `key_is` says what the store's key is:
-- 'integration' (an integration id; a source app of that source as written
-- by older code), 'source_app' (that source's app id; an integration id
-- where no row names it) or 'source_app_only'.
CREATE FUNCTION connection_integration_id(source text, key text, key_is text)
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

-- Fills integration_id from the row's key when the writer leaves it out,
-- and again when the key changes. Arguments: the source, the key column,
-- and what the key is (see connection_integration_id).
CREATE FUNCTION set_connection_integration_id()
RETURNS trigger
LANGUAGE plpgsql
AS $$
DECLARE
    key text := to_jsonb(NEW) ->> TG_ARGV[1];
BEGIN
    IF TG_OP = 'UPDATE'
       AND key IS DISTINCT FROM to_jsonb(OLD) ->> TG_ARGV[1]
       AND NEW.integration_id IS NOT DISTINCT FROM OLD.integration_id THEN
        NEW.integration_id := NULL;
    END IF;
    IF NEW.integration_id IS NULL THEN
        NEW.integration_id := connection_integration_id(TG_ARGV[0], key, TG_ARGV[2]);
    END IF;
    RETURN NEW;
END
$$;

-- Macro Connect: keyed by Connect's provider id, a source app.
ALTER TABLE connector_connections
    ADD COLUMN integration_id text REFERENCES integration_apps (id);
UPDATE connector_connections
SET integration_id = connection_integration_id('macro_connect', provider_id, 'source_app_only');
CREATE TRIGGER connector_connections_integration_id
    BEFORE INSERT OR UPDATE OF provider_id ON connector_connections
    FOR EACH ROW
    EXECUTE FUNCTION set_connection_integration_id('macro_connect', 'provider_id', 'source_app_only');

ALTER TABLE connector_grants
    ADD COLUMN integration_id text REFERENCES integration_apps (id);
UPDATE connector_grants
SET integration_id = connection_integration_id('macro_connect', provider_id, 'source_app_only');
CREATE TRIGGER connector_grants_integration_id
    BEFORE INSERT OR UPDATE OF provider_id ON connector_grants
    FOR EACH ROW
    EXECUTE FUNCTION set_connection_integration_id('macro_connect', 'provider_id', 'source_app_only');

-- Composio and Nango: keyed by the integration id (Composio's toolkit slug
-- in rows written by older code).
ALTER TABLE composio_connections
    ADD COLUMN integration_id text REFERENCES integration_apps (id);
UPDATE composio_connections
SET integration_id = connection_integration_id('composio', app_slug, 'integration');
CREATE TRIGGER composio_connections_integration_id
    BEFORE INSERT OR UPDATE OF app_slug ON composio_connections
    FOR EACH ROW
    EXECUTE FUNCTION set_connection_integration_id('composio', 'app_slug', 'integration');

ALTER TABLE nango_connections
    ADD COLUMN integration_id text REFERENCES integration_apps (id);
UPDATE nango_connections
SET integration_id = connection_integration_id('nango', app_slug, 'integration');
CREATE TRIGGER nango_connections_integration_id
    BEFORE INSERT OR UPDATE OF app_slug ON nango_connections
    FOR EACH ROW
    EXECUTE FUNCTION set_connection_integration_id('nango', 'app_slug', 'integration');

-- Pipedream (and the original Macro Connect's rows): keyed by a Pipedream
-- slug, which is the integration id where no Pipedream row names it.
ALTER TABLE pipedream_mcp_connections
    ADD COLUMN integration_id text REFERENCES integration_apps (id);
UPDATE pipedream_mcp_connections
SET integration_id = connection_integration_id('pipedream', app_slug, 'source_app');
CREATE TRIGGER pipedream_mcp_connections_integration_id
    BEFORE INSERT OR UPDATE OF app_slug ON pipedream_mcp_connections
    FOR EACH ROW
    EXECUTE FUNCTION set_connection_integration_id('pipedream', 'app_slug', 'source_app');

-- Native: the GitHub account link connects GitHub; a built-in vendor server
-- connects its overlay's integration.
ALTER TABLE github_links
    ADD COLUMN integration_id text NOT NULL DEFAULT 'github'
        CONSTRAINT github_links_integration_id_check CHECK (integration_id = 'github')
        CONSTRAINT github_links_integration_id_fkey REFERENCES integration_apps (id);

ALTER TABLE mcp_overlays
    ADD CONSTRAINT mcp_overlays_app_slug_fkey FOREIGN KEY (app_slug) REFERENCES integration_apps (id);
