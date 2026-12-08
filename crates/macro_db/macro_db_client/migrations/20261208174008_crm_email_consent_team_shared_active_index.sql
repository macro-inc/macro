-- no-transaction
-- Partial index for active promoted shared inboxes per team so shared-inbox
-- reads, domain guards, discovery, and orphan checks never walk all consent rows.
-- No IF NOT EXISTS: an interrupted build can leave an INVALID index, or a crash
-- after build completion can leave a valid index before SQLx records the
-- migration. Inspect both pg_index/pg_indexes (definition and indisvalid) and
-- _sqlx_migrations before dropping an invalid index or deciding whether to
-- adopt or drop-and-rebuild an unrecorded valid index.
CREATE INDEX CONCURRENTLY crm_email_consent_team_shared_active_idx
    ON crm_email_consent (team_id, link_id)
    WHERE owner_kind = 'shared' AND (enabled OR selected_enabled);
