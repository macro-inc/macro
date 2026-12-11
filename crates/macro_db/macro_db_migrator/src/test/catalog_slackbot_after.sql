-- After catalog_composio_slack_is_slackbot: the Composio Slack row names the
-- `slackbot` toolkit, every status is as before, and the change is in the
-- history as the row is now.
DO $$
BEGIN
    ASSERT NOT EXISTS (
        (SELECT integration_id, source, status FROM integrations
         EXCEPT SELECT * FROM slackbot_serving_before)
        UNION ALL
        (SELECT * FROM slackbot_serving_before
         EXCEPT SELECT integration_id, source, status FROM integrations)),
        'statuses differ from before';
    ASSERT (SELECT source_app FROM integrations
            WHERE integration_id = 'slack' AND source = 'composio') = 'slackbot';
    ASSERT EXISTS (
        SELECT 1 FROM integration_catalog_history AS history
        JOIN integrations AS live USING (integration_id, source)
        WHERE history.set_by = 'migration:catalog_composio_slack_is_slackbot'
          AND live.integration_id = 'slack' AND live.source = 'composio'
          AND history.before->>'source_app' = 'slack'
          AND history.after = to_jsonb(live)),
        'the change is not in the history';
END $$;
