-- Before catalog_split_integration_apps: the per-source rows and the history
-- as they stand, kept to compare.
CREATE TABLE split_rows_before AS
SELECT to_jsonb(integrations) AS row FROM integrations;

CREATE TABLE split_history_before AS
SELECT id, kind, integration_id, source, before, after FROM integration_catalog_history;

DO $$
BEGIN
    ASSERT (SELECT relkind FROM pg_class WHERE oid = 'integrations'::regclass) = 'r',
           'integrations is not a table before the split';
END $$;
