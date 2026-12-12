-- After catalog_split_integration_apps: integration_sources is the old table
-- with every row as it was (and the view `integrations` shows them as
-- before); integration_apps names every integration but Connect's products,
-- each recorded; the earlier history is untouched.
DO $$
BEGIN
    ASSERT (SELECT relkind FROM pg_class WHERE oid = 'integration_sources'::regclass) = 'r';
    ASSERT (SELECT relkind FROM pg_class WHERE oid = 'integrations'::regclass) = 'v';
    ASSERT NOT EXISTS (
        (SELECT to_jsonb(row) FROM integration_sources AS row EXCEPT SELECT row FROM split_rows_before)
        UNION ALL
        (SELECT row FROM split_rows_before EXCEPT SELECT to_jsonb(row) FROM integration_sources AS row)),
        'integration_sources differs from integrations before';
    ASSERT NOT EXISTS (
        (SELECT to_jsonb(row) FROM integrations AS row EXCEPT SELECT row FROM split_rows_before)
        UNION ALL
        (SELECT row FROM split_rows_before EXCEPT SELECT to_jsonb(row) FROM integrations AS row)),
        'the view differs from integrations before';
    ASSERT (SELECT array_agg(conname::text ORDER BY conname) FROM pg_constraint
            WHERE conrelid = 'integration_sources'::regclass AND contype <> 'n') = ARRAY[
                'integration_sources_check', 'integration_sources_endpoints_check',
                'integration_sources_integration_id_check', 'integration_sources_part_of_source_fkey',
                'integration_sources_pkey', 'integration_sources_source_app_check',
                'integration_sources_source_fkey', 'integration_sources_source_source_app_key'],
           'constraints not renamed';
    ASSERT to_regclass('integration_sources_one_serving') IS NOT NULL;

    -- One app per integration that is not a product.
    ASSERT NOT EXISTS (
        (SELECT DISTINCT integration_id FROM integration_sources
         WHERE integration_id NOT IN (
             SELECT integration_id FROM integration_sources WHERE part_of IS NOT NULL)
         EXCEPT SELECT id FROM integration_apps)
        UNION ALL
        (SELECT id FROM integration_apps
         EXCEPT SELECT integration_id FROM integration_sources)),
        'integration_apps is not one row per integration';
    ASSERT NOT EXISTS (
        SELECT 1 FROM integration_apps WHERE id IN (
            'google_docs', 'google_drive', 'google_sheets', 'microsoft_bookings',
            'microsoft_entra-id', 'microsoft_excel', 'microsoft_onedrive',
            'microsoft_onenote', 'microsoft_sharepoint')),
        'a product is named';
    ASSERT (SELECT name FROM integration_apps WHERE id = 'google') = 'Google Drive, Docs & Sheets';
    ASSERT (SELECT search @@ to_tsquery('simple', 'spreadsheets') FROM integration_apps
            WHERE id = 'google'),
           'Google is not found by spreadsheets';
    ASSERT (SELECT description LIKE '%OneNote%' AND description LIKE '%Entra ID%'
            FROM integration_apps WHERE id = 'microsoft');
    ASSERT (SELECT name FROM integration_apps WHERE id = 'slack') = 'Slack';
    -- An integration no list names is named by its id in words.
    ASSERT (SELECT name FROM integration_apps WHERE id = 'held_outside_snapshot_1')
           = 'Held Outside Snapshot 1';

    -- Every app recorded as it is; nothing earlier changed.
    ASSERT NOT EXISTS (
        SELECT 1 FROM integration_apps AS named
        WHERE NOT EXISTS (
            SELECT 1 FROM integration_catalog_history AS history
            WHERE history.kind = 'app' AND history.integration_id = named.id
              AND history.source IS NULL AND history.before IS NULL
              AND history.set_by = 'migration:catalog_split_integration_apps'
              AND history.after = to_jsonb(named) - 'search')),
        'an app is not in the history';
    ASSERT (SELECT count(*) FROM integration_catalog_history WHERE kind = 'app')
           = (SELECT count(*) FROM integration_apps);
    ASSERT NOT EXISTS (
        SELECT id, kind, integration_id, source, before, after
        FROM integration_catalog_history WHERE kind <> 'app'
        EXCEPT SELECT * FROM split_history_before),
        'the earlier history changed';
END $$;
