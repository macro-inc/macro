-- After the down migration of catalog_serve_connect_native_composio: every
-- row and source serves as before; the Composio rows it added stay, not
-- serving.
DO $$
BEGIN
    ASSERT NOT EXISTS (
        SELECT 1 FROM integrations AS row JOIN serve_only_rows_before AS before
            USING (integration_id, source)
        WHERE row.status <> before.status
           OR row.user_copy IS DISTINCT FROM before.user_copy
           OR row.status_set_by <> before.status_set_by),
        'a row is not as before';
    ASSERT NOT EXISTS (
        SELECT 1 FROM sources JOIN serve_only_sources_before AS before USING (id)
        WHERE sources.status <> before.status
           OR sources.status_set_by <> before.status_set_by),
        'a source is not as before';
    ASSERT NOT EXISTS (
        SELECT 1 FROM integrations AS row
        WHERE row.status IN ('healthy', 'degraded')
          AND NOT EXISTS (SELECT 1 FROM serve_only_rows_before AS before
                          WHERE before.integration_id = row.integration_id
                            AND before.source = row.source)),
        'an added row serves';
END $$;
