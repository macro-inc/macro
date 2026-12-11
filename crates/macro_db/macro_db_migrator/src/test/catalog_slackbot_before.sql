-- Before catalog_composio_slack_is_slackbot: the Composio Slack row names the
-- `slack` toolkit; what serves, kept to compare.
CREATE TABLE slackbot_serving_before AS
SELECT integration_id, source, status FROM integrations;

DO $$
BEGIN
    ASSERT (SELECT source_app FROM integrations
            WHERE integration_id = 'slack' AND source = 'composio') = 'slack',
           'the Composio Slack row does not name the slack toolkit';
END $$;
