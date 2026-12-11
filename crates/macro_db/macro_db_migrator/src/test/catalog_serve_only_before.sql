-- The catalog as the seed left it, to compare against after
-- catalog_serve_connect_native_composio and after its down migration.
CREATE TABLE serve_only_rows_before AS SELECT * FROM integrations;
CREATE TABLE serve_only_sources_before AS SELECT * FROM sources;
