-- no-transaction
-- Soup's document `NameContains` filter (Cmd+F in a list) matches
-- `d.name ILIKE '%term%'` inside the list's own filters. Without this index a
-- term that matches few or no names reads every document the viewer can
-- access, and the Drive list's plan became a sequential scan of "Document".
-- Recreates the index 20260622181002 dropped when name search moved to
-- OpenSearch.
-- Must stay a single statement: sqlx sends no-transaction migrations as one
-- simple-query batch, and a multi-statement batch gets an implicit
-- transaction, which CONCURRENTLY forbids. If an interrupted deploy leaves an
-- INVALID index behind, IF NOT EXISTS will not rebuild it -- drop it by hand
-- and re-run. Check with:
--   SELECT indexrelid::regclass FROM pg_index WHERE NOT indisvalid;
-- Rollback: DROP INDEX CONCURRENTLY IF EXISTS idx_document_name_trgm;
CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_document_name_trgm
    ON "Document" USING gin (name gin_trgm_ops);
