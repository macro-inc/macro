-- Stops the Composio Meta Ads row catalog_composio_serves_meta_ads served, if
-- still as it left it: back to its status, copy and status_set_by from
-- before, or `deprecating` for the row it added (rows are never deleted; a
-- connection may name it). Recorded in integration_catalog_history.

SET LOCAL lock_timeout = '5s';

WITH stopped AS (
    UPDATE integrations AS live
    SET status = coalesce((history.before->>'status')::serving_status, 'deprecating'),
        user_copy = CASE WHEN history.before IS NULL THEN live.user_copy
                         ELSE history.before->>'user_copy' END,
        status_since = now(),
        status_set_by = coalesce(history.before->>'status_set_by',
                                 'migration:catalog_composio_serves_meta_ads.down')
    FROM integration_catalog_history AS history, integrations AS prior
    WHERE history.set_by = 'migration:catalog_composio_serves_meta_ads'
      AND history.kind = 'integration'
      AND live.integration_id = history.integration_id
      AND live.source = history.source
      AND prior.integration_id = live.integration_id
      AND prior.source = live.source
      AND to_jsonb(prior) = history.after
    RETURNING live.integration_id, live.source,
              to_jsonb(prior) AS before, to_jsonb(live) AS after
)
INSERT INTO integration_catalog_history (set_by, reason, kind, integration_id, source, before, after)
SELECT 'migration:catalog_composio_serves_meta_ads.down',
       'Reverted catalog_composio_serves_meta_ads', 'integration', integration_id, source,
       before, after
FROM stopped;
