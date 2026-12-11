-- The connector catalog serves only Macro Connect's apps, Macro's own native
-- apps and a few Composio apps. Every other serving row stops serving: the
-- built-in directory of vendor MCP servers (every native row but GitHub's),
-- Nango's and Pipedream's.
--
-- Macro's native apps that serve: GitHub (the account link), the Google
-- (Gmail and Google Calendar) sign-in connection and IMAP. Only GitHub is a
-- row here: the Google and IMAP mail and calendar connections are linked
-- outside the connector catalog and this does not touch them.
--
-- Precedence, once per integration: Macro Connect, then native, then
-- Composio. Connect's rows are left as they are (it serves what it serves
-- in each environment); GitHub stays on native; Composio serves the apps of
-- its list that Connect does not serve, and its source turns healthy so they
-- show.
--
-- No row is deleted and no connection is touched. A row that stops serving
-- goes `deprecating`: its connections keep working, nudged to reconnect
-- where another row serves the integration. Servers added by URL (the
-- custom source) have no rows and are unaffected. Every change is recorded
-- in integration_catalog_history; the down migration reverses exactly the
-- rows still as this left them.
--
-- The tables are small (a few thousand rows, one per integration x source)
-- and only the catalog routes write them.

SET LOCAL lock_timeout = '5s';

-- Composio's apps (the seed's `composio_toolkits` and `composio_known`).
CREATE TEMPORARY TABLE composio_apps (integration_id text PRIMARY KEY, source_app text NOT NULL)
    ON COMMIT DROP;
INSERT INTO composio_apps (integration_id, source_app) VALUES
    ('google_calendar', 'googlecalendar'),
    ('google_docs', 'googledocs'),
    ('google_drive', 'googledrive'),
    ('google_meet', 'googlemeet'),
    ('google_sheets', 'googlesheets'),
    ('slack', 'slack');

-- A row for each Composio app the catalog has none for (the seed made one
-- only where a connection held it).
WITH inserted AS (
    INSERT INTO integrations (integration_id, source, source_app, status, status_set_by)
    SELECT app.integration_id, 'composio', app.source_app, 'deprecating',
           'migration:catalog_serve_connect_native_composio'
    FROM composio_apps AS app
    WHERE NOT EXISTS (
        SELECT 1 FROM integrations AS existing
        WHERE existing.source = 'composio'
          AND (existing.integration_id = app.integration_id
               OR existing.source_app = app.source_app))
    RETURNING *
)
INSERT INTO integration_catalog_history (set_by, reason, kind, integration_id, source, after)
SELECT status_set_by, 'Composio app added to the catalog: it serves where Connect does not',
       'integration', integration_id, source, to_jsonb(inserted)
FROM inserted;

-- The Composio rows that serve: its apps no Connect row serves.
CREATE TEMPORARY TABLE composio_serving (integration_id text PRIMARY KEY) ON COMMIT DROP;
INSERT INTO composio_serving (integration_id)
SELECT app.integration_id
FROM composio_apps AS app
JOIN integrations AS own ON own.source = 'composio' AND own.integration_id = app.integration_id
WHERE NOT EXISTS (
    SELECT 1 FROM integrations AS connect
    WHERE connect.integration_id = app.integration_id
      AND connect.source = 'macro_connect'
      AND connect.status IN ('healthy', 'degraded'));

-- Everything else that served stops: first, so no integration ever has two
-- serving rows (integrations_one_serving).
WITH stopped AS (
    UPDATE integrations AS serving
    SET status = 'deprecating',
        status_since = now(),
        status_set_by = 'migration:catalog_serve_connect_native_composio'
    FROM integrations AS prior
    WHERE prior.integration_id = serving.integration_id
      AND prior.source = serving.source
      AND serving.status IN ('healthy', 'degraded')
      AND serving.source <> 'macro_connect'
      AND NOT (serving.source = 'native' AND serving.integration_id = 'github')
      AND NOT (serving.source = 'composio'
               AND serving.integration_id IN (SELECT integration_id FROM composio_serving))
    RETURNING serving.integration_id, serving.source, serving.status_set_by,
              to_jsonb(prior) AS before, to_jsonb(serving) AS after
)
INSERT INTO integration_catalog_history (set_by, reason, kind, integration_id, source, before, after)
SELECT status_set_by,
       'The catalog serves only Macro Connect, Macro''s own apps and the Composio list',
       'integration', integration_id, source, before, after
FROM stopped;

WITH started AS (
    UPDATE integrations AS serving
    SET status = 'healthy',
        status_since = now(),
        status_set_by = 'migration:catalog_serve_connect_native_composio'
    FROM integrations AS prior
    WHERE prior.integration_id = serving.integration_id
      AND prior.source = serving.source
      AND serving.source = 'composio'
      AND serving.status NOT IN ('healthy', 'degraded')
      AND serving.integration_id IN (SELECT integration_id FROM composio_serving)
    RETURNING serving.integration_id, serving.source, serving.status_set_by,
              to_jsonb(prior) AS before, to_jsonb(serving) AS after
)
INSERT INTO integration_catalog_history (set_by, reason, kind, integration_id, source, before, after)
SELECT status_set_by, 'Composio serves the apps of its list that Connect does not',
       'integration', integration_id, source, before, after
FROM started;

WITH started AS (
    UPDATE sources AS source
    SET status = 'healthy',
        status_since = now(),
        status_set_by = 'migration:catalog_serve_connect_native_composio'
    FROM sources AS prior
    WHERE prior.id = source.id
      AND source.id = 'composio'
      AND source.status <> 'healthy'
    RETURNING source.id, source.status_set_by, to_jsonb(prior) AS before, to_jsonb(source) AS after
)
INSERT INTO integration_catalog_history (set_by, reason, kind, source, before, after)
SELECT status_set_by, 'Composio turned on to serve the apps of its list', 'source', id, before, after
FROM started;
