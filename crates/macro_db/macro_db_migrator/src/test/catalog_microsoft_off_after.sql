-- After catalog_macro_connect_microsoft_not_offered: no Microsoft row of
-- Macro Connect serves (deprecating, none deleted), no row serves the
-- integration or its products, every other row is as before, and each
-- change is in the history with its reason, as the row is now.
DO $$
BEGIN
    ASSERT NOT EXISTS (
        SELECT 1 FROM integration_sources
        WHERE (integration_id = 'microsoft' OR part_of = 'microsoft'
               OR integration_id IN (SELECT integration_id FROM integration_sources
                                     WHERE part_of = 'microsoft'))
          AND status IN ('healthy', 'degraded')),
        'a Microsoft row still serves';
    ASSERT (SELECT count(*) FROM integration_sources
            WHERE source = 'macro_connect' AND status = 'deprecating'
              AND (integration_id = 'microsoft' OR part_of = 'microsoft')) = 7,
        'the seven Macro Connect rows are not deprecating';
    ASSERT (SELECT count(*) FROM integration_sources)
           = (SELECT count(*) FROM microsoft_off_before),
        'a row was added or deleted';
    ASSERT NOT EXISTS (
        (SELECT integration_id, source, status FROM integration_sources
         WHERE NOT (source = 'macro_connect'
                    AND (integration_id = 'microsoft' OR part_of = 'microsoft'))
         EXCEPT SELECT * FROM microsoft_off_before)),
        'another row changed';
    ASSERT (SELECT count(*) FROM integration_catalog_history AS history
            JOIN integration_sources AS live USING (integration_id, source)
            WHERE history.set_by = 'migration:catalog_macro_connect_microsoft_not_offered'
              AND history.reason
                  = 'Microsoft not ready for end users: Entra publisher verification pending'
              AND history.before->>'status' = 'healthy'
              AND history.after = to_jsonb(live)) = 7,
        'the changes are not in the history';
END $$;
