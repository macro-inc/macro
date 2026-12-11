-- After the down migration of catalog_composio_serves_only_slack: Composio
-- serves Google Calendar, Google Meet and Slack again.
DO $$
BEGIN
    ASSERT (SELECT array_agg(integration_id ORDER BY integration_id) FROM integrations
            WHERE source = 'composio' AND status IN ('healthy', 'degraded'))
           = ARRAY['google_calendar', 'google_meet', 'slack'],
           'Composio does not serve as before';
    ASSERT (SELECT count(*) FROM integrations
            WHERE source = 'composio' AND integration_id IN ('google_calendar', 'google_meet')
              AND status_set_by = 'migration:catalog_serve_connect_native_composio') = 2;
END $$;
