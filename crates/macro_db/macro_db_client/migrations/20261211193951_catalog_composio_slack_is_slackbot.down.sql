-- Puts the Composio Slack row catalog_composio_slack_is_slackbot moved back
-- on the `slack` toolkit, if it is still as that left it, with the
-- status_set_by it had. Recorded in integration_catalog_history.

SET LOCAL lock_timeout = '5s';

WITH reverted AS (
    UPDATE integrations AS live
    SET source_app = history.before->>'source_app',
        status_since = now(),
        status_set_by = history.before->>'status_set_by'
    FROM integration_catalog_history AS history, integrations AS prior
    WHERE history.set_by = 'migration:catalog_composio_slack_is_slackbot'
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
SELECT 'migration:catalog_composio_slack_is_slackbot.down',
       'Reverted catalog_composio_slack_is_slackbot', 'integration', integration_id, source,
       before, after
FROM reverted;
