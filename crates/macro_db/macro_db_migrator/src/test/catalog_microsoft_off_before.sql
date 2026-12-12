-- Before catalog_macro_connect_microsoft_not_offered: Macro Connect serves
-- Microsoft and its products; every status, kept to compare.
CREATE TABLE microsoft_off_before AS
SELECT integration_id, source, status FROM integration_sources;

DO $$
BEGIN
    ASSERT (SELECT status FROM integration_sources
            WHERE integration_id = 'microsoft' AND source = 'macro_connect') = 'healthy',
           'Macro Connect does not serve Microsoft';
    ASSERT (SELECT count(*) FROM integration_sources
            WHERE part_of = 'microsoft' AND source = 'macro_connect'
              AND status = 'healthy') = 6,
           'Macro Connect does not serve Microsoft''s six products';
END $$;
