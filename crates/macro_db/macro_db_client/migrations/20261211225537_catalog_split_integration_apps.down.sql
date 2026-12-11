-- Undoes catalog_split_integration_apps: integration_apps and its history go,
-- the view goes, and integration_sources is `integrations` again with its
-- old index and constraint names.

SET LOCAL lock_timeout = '5s';

DROP TABLE integration_apps;

DELETE FROM integration_catalog_history WHERE kind = 'app';
ALTER TABLE integration_catalog_history
    DROP CONSTRAINT integration_catalog_history_source_check,
    DROP CONSTRAINT integration_catalog_history_kind_check,
    ADD CONSTRAINT integration_catalog_history_kind_check
        CHECK (kind IN ('source', 'integration')),
    ALTER COLUMN source SET NOT NULL;

DROP VIEW integrations;

ALTER INDEX integration_sources_one_serving RENAME TO integrations_one_serving;
ALTER TABLE integration_sources
    RENAME CONSTRAINT integration_sources_source_fkey TO integrations_source_fkey;
ALTER TABLE integration_sources
    RENAME CONSTRAINT integration_sources_part_of_source_fkey TO integrations_part_of_source_fkey;
ALTER TABLE integration_sources
    RENAME CONSTRAINT integration_sources_source_app_check TO integrations_source_app_check;
ALTER TABLE integration_sources
    RENAME CONSTRAINT integration_sources_integration_id_check TO integrations_integration_id_check;
ALTER TABLE integration_sources
    RENAME CONSTRAINT integration_sources_endpoints_check TO integrations_endpoints_check;
ALTER TABLE integration_sources RENAME CONSTRAINT integration_sources_check TO integrations_check;
ALTER TABLE integration_sources
    RENAME CONSTRAINT integration_sources_source_source_app_key TO integrations_source_source_app_key;
ALTER TABLE integration_sources RENAME CONSTRAINT integration_sources_pkey TO integrations_pkey;
ALTER TABLE integration_sources RENAME TO integrations;
