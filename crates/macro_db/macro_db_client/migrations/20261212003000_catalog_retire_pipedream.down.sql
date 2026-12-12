-- Undoes catalog_retire_pipedream: the pipedream source is `degraded` with
-- its outage copy again, and its folded rows are under their own spelling.
-- Each change is recorded in integration_catalog_history.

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
    SELECT row.*
    FROM integration_sources AS row
    JOIN pipedream_folds AS fold
      ON fold.source_app = row.source_app AND fold.integration_id = row.integration_id
    WHERE row.source = 'pipedream'
),
unfolded AS (
    UPDATE integration_sources AS row
    SET integration_id = row.source_app,
        status_since = now(),
        status_set_by = 'migration:catalog_retire_pipedream.down'
    FROM before
    WHERE row.source = 'pipedream' AND row.source_app = before.source_app
    RETURNING row.*
)
INSERT INTO integration_catalog_history (set_by, reason, kind, integration_id, source, before, after)
SELECT unfolded.status_set_by, 'unfolded', 'integration', unfolded.integration_id, unfolded.source,
       to_jsonb(before), to_jsonb(unfolded)
FROM unfolded
JOIN before ON before.source_app = unfolded.source_app;

WITH before AS (
    SELECT * FROM sources WHERE id = 'pipedream'
),
restored AS (
    UPDATE sources
    SET status = 'degraded',
        user_copy = 'We are currently experiencing an upstream issue with third party AI connections (MCPs).',
        status_since = now(),
        status_set_by = 'migration:catalog_retire_pipedream.down'
    WHERE id = 'pipedream'
    RETURNING *
)
INSERT INTO integration_catalog_history (set_by, reason, kind, source, before, after)
SELECT restored.status_set_by, 'restored', 'source', restored.id, to_jsonb(before), to_jsonb(restored)
FROM restored
JOIN before ON before.id = restored.id;
