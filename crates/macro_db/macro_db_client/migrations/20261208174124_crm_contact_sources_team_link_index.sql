-- no-transaction
-- No IF NOT EXISTS: an interrupted build can leave an INVALID index. Inspect
-- pg_index and drop only that invalid index before retrying this migration.
CREATE INDEX CONCURRENTLY crm_contact_sources_team_link_idx
    ON crm_contact_sources (team_id, link_id);
