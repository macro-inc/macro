-- After the down migration of catalog_composio_slack_is_slackbot: the row
-- names the `slack` toolkit again, statuses as before, revert recorded.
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
            WHERE integration_id = 'slack' AND source = 'composio') = 'slack';
    ASSERT EXISTS (
        SELECT 1 FROM integration_catalog_history
        WHERE set_by = 'migration:catalog_composio_slack_is_slackbot.down'
          AND integration_id = 'slack' AND source = 'composio'),
        'the revert is not in the history';
END $$;
