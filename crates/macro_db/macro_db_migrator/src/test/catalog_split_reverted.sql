-- After catalog_split_integration_apps' down migration: integrations is the
-- table again with every row and constraint name as before, and nothing of
-- integration_apps is left.
DO $$
BEGIN
    ASSERT (SELECT relkind FROM pg_class WHERE oid = 'integrations'::regclass) = 'r';
    ASSERT to_regclass('integration_sources') IS NULL;
    ASSERT to_regclass('integration_apps') IS NULL;
    ASSERT to_regclass('integrations_one_serving') IS NOT NULL;
    ASSERT NOT EXISTS (
        (SELECT to_jsonb(row) FROM integrations AS row EXCEPT SELECT row FROM split_rows_before)
        UNION ALL
        (SELECT row FROM split_rows_before EXCEPT SELECT to_jsonb(row) FROM integrations AS row)),
        'integrations differs from before';
    ASSERT (SELECT array_agg(conname::text ORDER BY conname) FROM pg_constraint
            WHERE conrelid = 'integrations'::regclass AND contype <> 'n') = ARRAY[
                'integrations_check', 'integrations_endpoints_check',
                'integrations_integration_id_check', 'integrations_part_of_source_fkey',
                'integrations_pkey', 'integrations_source_app_check',
                'integrations_source_fkey', 'integrations_source_source_app_key'],
           'constraint names not restored';
    ASSERT NOT EXISTS (
        (SELECT id, kind, integration_id, source, before, after FROM integration_catalog_history
         EXCEPT SELECT * FROM split_history_before)
        UNION ALL
        (SELECT * FROM split_history_before
         EXCEPT SELECT id, kind, integration_id, source, before, after
         FROM integration_catalog_history)),
        'the history differs from before';
    ASSERT (SELECT attnotnull FROM pg_attribute
            WHERE attrelid = 'integration_catalog_history'::regclass AND attname = 'source');
END $$;
