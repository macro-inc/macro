-- Composio serves Slack through its `slackbot` toolkit (a bot identity in the
-- workspace), not its `slack` toolkit: the Composio projects of dev and prd
-- have an enabled auth config for `slackbot` only. The catalog's Composio
-- Slack row keeps the integration `slack` (users still see Slack) and names
-- the `slackbot` toolkit.
--
-- Connections made under the `slack` toolkit keep their rows and count for
-- Slack, needing reconnection: their auth config is no longer enabled, and a
-- reconnect makes a `slackbot` connection.
--
-- Recorded in integration_catalog_history; the down migration puts the row
-- back to `slack` if it is still as this left it. The table is small and
-- only the catalog routes write it.

SET LOCAL lock_timeout = '5s';

WITH moved AS (
    UPDATE integrations AS moving
    SET source_app = 'slackbot',
        status_since = now(),
        status_set_by = 'migration:catalog_composio_slack_is_slackbot'
    FROM integrations AS prior
    WHERE prior.integration_id = moving.integration_id
      AND prior.source = moving.source
      AND moving.integration_id = 'slack'
      AND moving.source = 'composio'
      AND moving.source_app = 'slack'
      AND NOT EXISTS (
          SELECT 1 FROM integrations AS other
          WHERE other.source = 'composio' AND other.source_app = 'slackbot')
    RETURNING moving.integration_id, moving.source, moving.status_set_by,
              to_jsonb(prior) AS before, to_jsonb(moving) AS after
)
INSERT INTO integration_catalog_history (set_by, reason, kind, integration_id, source, before, after)
SELECT status_set_by, 'Composio serves Slack through its slackbot toolkit',
       'integration', integration_id, source, before, after
FROM moved;
