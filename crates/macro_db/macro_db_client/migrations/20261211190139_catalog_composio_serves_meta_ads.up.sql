-- Composio serves Meta Ads (its `metaads` toolkit, Macro's app `meta_ads`):
-- the Composio projects of dev and prd have an enabled auth config for it,
-- and no other source serves it.
--
-- Adds the `composio` row if the catalog has none, else turns the existing
-- one healthy, unless another row already serves Meta Ads. Every change is
-- recorded in integration_catalog_history; the down migration stops the row
-- again if it is still as this left it. The table is small and only the
-- catalog routes write it.

SET LOCAL lock_timeout = '5s';

WITH inserted AS (
    INSERT INTO integrations (integration_id, source, source_app, status, status_set_by)
    SELECT 'meta_ads', 'composio', 'metaads', 'healthy',
           'migration:catalog_composio_serves_meta_ads'
    WHERE NOT EXISTS (
        SELECT 1 FROM integrations AS existing
        WHERE (existing.source = 'composio'
               AND (existing.integration_id = 'meta_ads' OR existing.source_app = 'metaads'))
           OR (existing.integration_id = 'meta_ads'
               AND existing.status IN ('healthy', 'degraded')))
    RETURNING *
)
INSERT INTO integration_catalog_history (set_by, reason, kind, integration_id, source, after)
SELECT status_set_by, 'Composio serves Meta Ads', 'integration', integration_id, source,
       to_jsonb(inserted)
FROM inserted;

WITH started AS (
    UPDATE integrations AS serving
    SET status = 'healthy',
        status_since = now(),
        status_set_by = 'migration:catalog_composio_serves_meta_ads'
    FROM integrations AS prior
    WHERE prior.integration_id = serving.integration_id
      AND prior.source = serving.source
      AND serving.integration_id = 'meta_ads'
      AND serving.source = 'composio'
      AND serving.source_app = 'metaads'
      AND serving.status NOT IN ('healthy', 'degraded')
      AND NOT EXISTS (
          SELECT 1 FROM integrations AS other
          WHERE other.integration_id = serving.integration_id
            AND other.source <> serving.source
            AND other.status IN ('healthy', 'degraded'))
    RETURNING serving.integration_id, serving.source, serving.status_set_by,
              to_jsonb(prior) AS before, to_jsonb(serving) AS after
)
INSERT INTO integration_catalog_history (set_by, reason, kind, integration_id, source, before, after)
SELECT status_set_by, 'Composio serves Meta Ads', 'integration', integration_id, source,
       before, after
FROM started;
