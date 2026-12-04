-- no-transaction
-- Keep source and key in one expression: stale stats must not choose a source-only scan.
-- Keep one statement: CONCURRENTLY cannot run in a multi-statement implicit transaction.
-- An interrupted build can leave an INVALID index; inspect pg_index and repair before retrying.
-- Rollback: DROP INDEX CONCURRENTLY IF EXISTS idx_foreign_entity_github_source_key_record;
CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_foreign_entity_github_source_key_record
    ON foreign_entity ((ARRAY[stored_for_id, stored_for_auth_entity, lower(foreign_entity_id)]), id)
    WHERE foreign_entity_source = 'github_pull_request';
