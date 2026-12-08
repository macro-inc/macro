-- no-transaction
-- No IF NOT EXISTS: an interrupted build can leave an INVALID index. Inspect
-- pg_index and drop only that invalid index before retrying this migration.
CREATE INDEX CONCURRENTLY crm_contact_emails_team_address_idx
    ON crm_contact_emails (team_id, email, contact_id);
