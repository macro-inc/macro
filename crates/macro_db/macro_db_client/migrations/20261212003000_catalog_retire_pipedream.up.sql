-- Retires the pipedream source: it is `deprecated` as a whole, with no copy
-- (its outage copy described an outage, not the retirement). A retired
-- source's connections are listed nowhere; the web lists the apps they were
-- to apart, to connect again.
--
-- Its rows under an old spelling of an integration that another source now
-- serves are folded onto that integration, so a held connection names the
-- app users connect today (`confluence` is `confluence-mcp`). A row is
-- folded only while nothing else of the pipedream source holds the
-- integration; a slug whose app Pipedream also listed under Macro's id
-- (`linear_app` beside `linear`) is folded by the source itself.
--
-- Every change is recorded in integration_catalog_history, as the catalog
-- write path does.

SET LOCAL lock_timeout = '5s';

CREATE TEMPORARY TABLE pipedream_folds (source_app text PRIMARY KEY, integration_id text NOT NULL)
ON COMMIT DROP;
INSERT INTO pipedream_folds (source_app, integration_id) VALUES
    ('asana', 'asana-mcp'),
    ('attio', 'attio-mcp'),
    ('clickup', 'clickup-mcp'),
    ('confluence', 'confluence-mcp'),
    ('exa', 'exa-mcp'),
    ('mercury', 'mercury-mcp'),
    ('microsoft_entra_id', 'microsoft_entra-id');

WITH before AS (
    SELECT row.*, fold.integration_id AS folded_to
    FROM integration_sources AS row
    JOIN pipedream_folds AS fold ON fold.source_app = row.source_app
    WHERE row.source = 'pipedream'
      AND row.integration_id = row.source_app
      AND NOT EXISTS (
          SELECT 1 FROM integration_sources AS taken
          WHERE taken.source = 'pipedream' AND taken.integration_id = fold.integration_id)
),
folded AS (
    UPDATE integration_sources AS row
    SET integration_id = before.folded_to,
        status_since = now(),
        status_set_by = 'migration:catalog_retire_pipedream'
    FROM before
    WHERE row.source = 'pipedream' AND row.source_app = before.source_app
    RETURNING row.*
)
INSERT INTO integration_catalog_history (set_by, reason, kind, integration_id, source, before, after)
SELECT folded.status_set_by, 'folded onto the integration served today', 'integration',
       folded.integration_id, folded.source,
       to_jsonb(before) - 'folded_to', to_jsonb(folded)
FROM folded
JOIN before ON before.source_app = folded.source_app;

WITH before AS (
    SELECT * FROM sources WHERE id = 'pipedream'
),
retired AS (
    UPDATE sources
    SET status = 'deprecated',
        user_copy = NULL,
        status_since = now(),
        status_set_by = 'migration:catalog_retire_pipedream'
    WHERE id = 'pipedream'
    RETURNING *
)
INSERT INTO integration_catalog_history (set_by, reason, kind, source, before, after)
SELECT retired.status_set_by, 'retired', 'source', retired.id, to_jsonb(before), to_jsonb(retired)
FROM retired
JOIN before ON before.id = retired.id;
