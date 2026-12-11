-- Composio serves only Slack. catalog_serve_connect_native_composio made it
-- serve Google Calendar and Google Meet too; Google is Connect's Google app
-- and Macro's own Gmail/Google Calendar sign-in, so those rows stop serving.
--
-- No row is deleted: a Composio row that stops serving goes `deprecating`
-- and its connections keep working. Every change is recorded in
-- integration_catalog_history; the down migration reverses the rows still
-- as this left them. The table is small and only the catalog routes write it.

SET LOCAL lock_timeout = '5s';

WITH stopped AS (
    UPDATE integrations AS serving
    SET status = 'deprecating',
        status_since = now(),
        status_set_by = 'migration:catalog_composio_serves_only_slack'
    FROM integrations AS prior
    WHERE prior.integration_id = serving.integration_id
      AND prior.source = serving.source
      AND serving.source = 'composio'
      AND serving.integration_id <> 'slack'
      AND serving.status IN ('healthy', 'degraded')
    RETURNING serving.integration_id, serving.source, serving.status_set_by,
              to_jsonb(prior) AS before, to_jsonb(serving) AS after
)
INSERT INTO integration_catalog_history (set_by, reason, kind, integration_id, source, before, after)
SELECT status_set_by,
       'Composio serves only Slack: Google is Connect''s Google app and Macro''s own sign-in',
       'integration', integration_id, source, before, after
FROM stopped;
