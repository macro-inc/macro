-- After the down migration of catalog_macro_connect_microsoft_not_offered:
-- every status is as before, and the revert is recorded.
DO $$
BEGIN
    ASSERT NOT EXISTS (
        (SELECT integration_id, source, status FROM integration_sources
         EXCEPT SELECT * FROM microsoft_off_before)
        UNION ALL
        (SELECT * FROM microsoft_off_before
         EXCEPT SELECT integration_id, source, status FROM integration_sources)),
        'statuses differ from before';
    ASSERT (SELECT count(*) FROM integration_catalog_history
            WHERE set_by = 'migration:catalog_macro_connect_microsoft_not_offered.down') = 7,
        'the revert is not in the history';
END $$;
