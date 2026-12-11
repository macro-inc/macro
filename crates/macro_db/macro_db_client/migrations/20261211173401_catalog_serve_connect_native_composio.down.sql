-- Restores the serving state from before catalog_serve_connect_native_composio,
-- from its history: each row and source it changed, if still as it left
-- them (a later operator change stays), goes back to its status, copy and
-- status_set_by from before. The Composio rows it added stay, not serving
-- (rows are never deleted; a connection may name them). Recorded in
-- integration_catalog_history.

SET LOCAL lock_timeout = '5s';

-- Per row this changed: its state before (or, for a row it added, the state
-- it added) and the state it left.
CREATE TEMPORARY TABLE restore_rows ON COMMIT DROP AS
SELECT DISTINCT ON (history.integration_id, history.source)
       history.integration_id, history.source,
       (SELECT coalesce(earliest.before, earliest.after)
        FROM integration_catalog_history AS earliest
        WHERE earliest.set_by = 'migration:catalog_serve_connect_native_composio'
          AND earliest.kind = 'integration'
          AND earliest.integration_id = history.integration_id
          AND earliest.source = history.source
        ORDER BY earliest.id
        LIMIT 1) AS restored,
       history.after AS left_as
FROM integration_catalog_history AS history
WHERE history.set_by = 'migration:catalog_serve_connect_native_composio'
  AND history.kind = 'integration'
ORDER BY history.integration_id, history.source, history.id DESC;
-- A row it only added already is as it added it.
DELETE FROM restore_rows WHERE restored = left_as;

-- Rows going back to not serving earliest, so no integration ever has two
-- serving rows (integrations_one_serving); then the ones serving again.
WITH restored AS (
    UPDATE integrations AS live
    SET status = (restore.restored->>'status')::serving_status,
        user_copy = restore.restored->>'user_copy',
        status_since = now(),
        status_set_by = restore.restored->>'status_set_by'
    FROM restore_rows AS restore, integrations AS prior
    WHERE live.integration_id = restore.integration_id
      AND live.source = restore.source
      AND prior.integration_id = live.integration_id
      AND prior.source = live.source
      AND to_jsonb(prior) = restore.left_as
      AND restore.restored->>'status' NOT IN ('healthy', 'degraded')
    RETURNING live.integration_id, live.source,
              to_jsonb(prior) AS before, to_jsonb(live) AS after
)
INSERT INTO integration_catalog_history (set_by, reason, kind, integration_id, source, before, after)
SELECT 'migration:catalog_serve_connect_native_composio.down',
       'Reverted catalog_serve_connect_native_composio', 'integration', integration_id, source,
       before, after
FROM restored;

WITH restored AS (
    UPDATE integrations AS live
    SET status = (restore.restored->>'status')::serving_status,
        user_copy = restore.restored->>'user_copy',
        status_since = now(),
        status_set_by = restore.restored->>'status_set_by'
    FROM restore_rows AS restore, integrations AS prior
    WHERE live.integration_id = restore.integration_id
      AND live.source = restore.source
      AND prior.integration_id = live.integration_id
      AND prior.source = live.source
      AND to_jsonb(prior) = restore.left_as
      AND restore.restored->>'status' IN ('healthy', 'degraded')
      -- Unless another row has served it since.
      AND NOT EXISTS (
          SELECT 1 FROM integrations AS other
          WHERE other.integration_id = live.integration_id
            AND other.source <> live.source
            AND other.status IN ('healthy', 'degraded'))
    RETURNING live.integration_id, live.source,
              to_jsonb(prior) AS before, to_jsonb(live) AS after
)
INSERT INTO integration_catalog_history (set_by, reason, kind, integration_id, source, before, after)
SELECT 'migration:catalog_serve_connect_native_composio.down',
       'Reverted catalog_serve_connect_native_composio', 'integration', integration_id, source,
       before, after
FROM restored;

WITH restored AS (
    UPDATE sources AS live
    SET status = (history.before->>'status')::serving_status,
        user_copy = history.before->>'user_copy',
        status_since = now(),
        status_set_by = history.before->>'status_set_by'
    FROM integration_catalog_history AS history, sources AS prior
    WHERE history.set_by = 'migration:catalog_serve_connect_native_composio'
      AND history.kind = 'source'
      AND live.id = history.source
      AND prior.id = live.id
      AND to_jsonb(prior) = history.after
    RETURNING live.id, to_jsonb(prior) AS before, to_jsonb(live) AS after
)
INSERT INTO integration_catalog_history (set_by, reason, kind, source, before, after)
SELECT 'migration:catalog_serve_connect_native_composio.down',
       'Reverted catalog_serve_connect_native_composio', 'source', id, before, after
FROM restored;
