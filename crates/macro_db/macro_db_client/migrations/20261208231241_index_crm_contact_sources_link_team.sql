-- no-transaction
-- Backs index-only skip-scans of distinct teams per mailbox link in
-- get_team_ids_for_link(active_only = false) as well as link_id FK cascades
-- and removal qualification. Built CONCURRENTLY as the file's only statement.
-- An interrupted build leaves an INVALID index that IF NOT EXISTS skips; check
-- `SELECT indisvalid FROM pg_index WHERE indexrelid = to_regclass('crm_contact_sources_link_team_idx')`
-- and drop an invalid index (`DROP INDEX CONCURRENTLY crm_contact_sources_link_team_idx`) before retrying.
CREATE INDEX CONCURRENTLY IF NOT EXISTS crm_contact_sources_link_team_idx
    ON crm_contact_sources (link_id, team_id);
