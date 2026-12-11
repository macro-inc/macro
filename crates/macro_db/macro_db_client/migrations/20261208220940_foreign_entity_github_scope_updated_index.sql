-- no-transaction
-- Pull request listings sorted by update time walk one scope's records in page order and stop at
-- the page size, instead of reading every record the scope holds.
-- Keep one statement: CONCURRENTLY cannot run in a multi-statement implicit transaction.
-- An interrupted build can leave an INVALID index; drop it before running this again.
-- Rollback: DROP INDEX CONCURRENTLY IF EXISTS idx_foreign_entity_github_scope_updated;
CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_foreign_entity_github_scope_updated
    ON foreign_entity (stored_for_id, stored_for_auth_entity, updated_at, id)
    WHERE foreign_entity_source = 'github_pull_request';
