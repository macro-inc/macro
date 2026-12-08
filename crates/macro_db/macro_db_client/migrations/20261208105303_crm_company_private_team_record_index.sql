-- no-transaction
-- No IF NOT EXISTS: a failed concurrent build can leave an INVALID index.
-- Inspect pg_index and drop only that invalid index before retrying this migration.
CREATE INDEX CONCURRENTLY crm_companies_private_team_record_idx
    ON crm_companies (team_id, id) WHERE visibility = 'private';
