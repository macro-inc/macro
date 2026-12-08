-- no-transaction
-- Stack publication resolves all source records across repository casing.
-- If interrupted, drop only an invalid index before retrying this migration.
-- Rollback: DROP INDEX CONCURRENTLY idx_foreign_entity_github_lower_key;
CREATE INDEX CONCURRENTLY idx_foreign_entity_github_lower_key
    ON foreign_entity (lower(foreign_entity_id), id)
    WHERE foreign_entity_source = 'github_pull_request';
