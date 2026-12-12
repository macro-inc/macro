-- Serves again the Macro Connect Microsoft rows
-- catalog_macro_connect_microsoft_not_offered stopped, if still as it left
-- them and nothing else serves their integration since. Recorded in
-- integration_catalog_history.

SET LOCAL lock_timeout = '5s';

WITH restored AS (
    UPDATE integration_sources AS live
    SET status = (history.before->>'status')::serving_status,
        user_copy = history.before->>'user_copy',
        status_since = now(),
        status_set_by = history.before->>'status_set_by'
    FROM integration_catalog_history AS history, integration_sources AS prior
    WHERE history.set_by = 'migration:catalog_macro_connect_microsoft_not_offered'
      AND history.kind = 'integration'
      AND live.integration_id = history.integration_id
      AND live.source = history.source
      AND prior.integration_id = live.integration_id
      AND prior.source = live.source
      AND to_jsonb(prior) = history.after
      AND NOT EXISTS (
          SELECT 1 FROM integration_sources AS other
          WHERE other.integration_id = live.integration_id
            AND other.source <> live.source
            AND other.status IN ('healthy', 'degraded'))
    RETURNING live.integration_id, live.source,
              to_jsonb(prior) AS before, to_jsonb(live) AS after
)
INSERT INTO integration_catalog_history (set_by, reason, kind, integration_id, source, before, after)
SELECT 'migration:catalog_macro_connect_microsoft_not_offered.down',
       'Reverted catalog_macro_connect_microsoft_not_offered', 'integration', integration_id,
       source, before, after
FROM restored;
