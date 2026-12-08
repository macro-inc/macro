-- no-transaction
-- No IF NOT EXISTS: an interrupted build can leave an INVALID index, or a crash
-- after build completion can leave a valid index before SQLx records the
-- migration. Inspect both pg_index/pg_indexes (definition and indisvalid) and
-- _sqlx_migrations before dropping an invalid index or deciding whether to
-- adopt or drop-and-rebuild an unrecorded valid index.
CREATE INDEX CONCURRENTLY crm_contact_sources_team_link_idx
    ON crm_contact_sources (team_id, link_id);
