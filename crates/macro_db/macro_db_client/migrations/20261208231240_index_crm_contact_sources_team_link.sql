-- no-transaction
-- Backs team-scoped source lookups by (team_id, link_id). Built CONCURRENTLY
-- as the file's only statement so writers keep running. An interrupted build
-- leaves an INVALID index that IF NOT EXISTS skips; check
-- `SELECT indisvalid FROM pg_index WHERE indexrelid = to_regclass('crm_contact_sources_team_link_idx')`
-- and drop an invalid index (`DROP INDEX CONCURRENTLY crm_contact_sources_team_link_idx`) before retrying.
CREATE INDEX CONCURRENTLY IF NOT EXISTS crm_contact_sources_team_link_idx
    ON crm_contact_sources (team_id, link_id);
