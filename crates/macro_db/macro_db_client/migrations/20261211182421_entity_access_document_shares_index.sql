-- no-transaction
-- Search lists the documents a caller can open but does not own, and finds
-- the caller's own documents by owner in OpenSearch. A direct user owner grant
-- (access_level owner, source_type user, no folder) is only ever written for
-- the document's owner, so every other document grant is one that may reach a
-- document the caller does not own. This index holds just those, by source,
-- and `shared_documents_by_source.sql` reads a caller's list from it without
-- reading "Document". Queries repeat its predicate literally.
--
-- Must stay a single statement: sqlx sends no-transaction migrations as one
-- simple-query batch, and CONCURRENTLY cannot run inside a transaction. No IF
-- NOT EXISTS and no lock_timeout: a lock timeout in a later phase of the build
-- would itself leave an INVALID index, and IF NOT EXISTS would then record
-- success over it. If an interrupted build leaves an INVALID index, the next
-- run fails on it instead. Check with
--   SELECT indisvalid FROM pg_index WHERE indexrelid = to_regclass('idx_entity_access_document_shares');
-- and if false run DROP INDEX CONCURRENTLY idx_entity_access_document_shares
-- before running migrations again.
-- Rollback: DROP INDEX CONCURRENTLY IF EXISTS idx_entity_access_document_shares;
CREATE INDEX CONCURRENTLY idx_entity_access_document_shares
    ON entity_access (source_id, entity_id)
    WHERE entity_type = 'document'
        AND (access_level <> 'owner' OR source_type <> 'user' OR granted_from_project_id IS NOT NULL);
