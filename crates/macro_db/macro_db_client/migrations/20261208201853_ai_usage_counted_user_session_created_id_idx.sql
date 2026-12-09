-- no-transaction
-- Counted-only session-filtered keyset-paginated user ledger queries
-- (GET /ai-usage/ledger with both agent_session_id and counted_only=true)
-- filter by user_id, agent_session_id, count_usage = TRUE, and created_at
-- range, and sort by (created_at DESC, id DESC) with a
-- (created_at, id) < ($before_at, $before_id) cursor. Including
-- count_usage = TRUE in the partial index predicate ensures large sessions
-- with only uncounted rows read zero rows instead of heap-filtering every
-- row in the session.
-- Must stay a single statement: sqlx sends no-transaction migrations as one
-- simple-query batch, and a multi-statement batch gets an implicit
-- transaction, which CONCURRENTLY forbids. If an interrupted deploy leaves an
-- INVALID index behind, IF NOT EXISTS will not rebuild it -- drop it by hand
-- and re-run. Check with:
--   SELECT indexrelid::regclass FROM pg_index WHERE NOT indisvalid;
-- Rollback: DROP INDEX CONCURRENTLY IF EXISTS ai_usage_counted_user_session_created_id_idx;
CREATE INDEX CONCURRENTLY IF NOT EXISTS ai_usage_counted_user_session_created_id_idx
    ON ai_usage (user_id, agent_session_id, created_at DESC, id DESC)
    WHERE agent_session_id IS NOT NULL AND count_usage = TRUE;
