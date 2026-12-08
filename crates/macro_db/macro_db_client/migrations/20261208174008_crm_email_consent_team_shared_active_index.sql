-- no-transaction
-- Partial index for active promoted shared inboxes per team so shared-inbox
-- reads, domain guards, discovery, and orphan checks never walk all consent rows.
-- No IF NOT EXISTS: an interrupted build can leave an INVALID index. Inspect
-- pg_index and drop only that invalid index before retrying this migration.
CREATE INDEX CONCURRENTLY crm_email_consent_team_shared_active_idx
    ON crm_email_consent (team_id, link_id)
    WHERE owner_kind = 'shared' AND (enabled OR selected_enabled);
