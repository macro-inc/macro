-- no-transaction
-- Session-filtered keyset-paginated user ledger queries (GET /ai-usage/ledger
-- with agent_session_id) filter by user_id, agent_session_id, and created_at
-- range, and sort by (created_at DESC, id DESC) with a
-- (created_at, id) < ($before_at, $before_id) cursor. Leading with
-- (user_id, agent_session_id) guarantees absent sessions or sessions owned by
-- another user read zero rows even under generic plans, and including
-- (created_at DESC, id DESC) bounds timestamp tie groups at LIMIT.
-- Must stay a single statement: sqlx sends no-transaction migrations as one
-- simple-query batch, and a multi-statement batch gets an implicit
-- transaction, which CONCURRENTLY forbids. If an interrupted deploy leaves an
-- INVALID index behind, IF NOT EXISTS will not rebuild it -- drop it by hand
-- and re-run. Check with:
--   SELECT indexrelid::regclass FROM pg_index WHERE NOT indisvalid;
-- Rollback: DROP INDEX CONCURRENTLY IF EXISTS ai_usage_user_session_created_id_idx;
CREATE INDEX CONCURRENTLY IF NOT EXISTS ai_usage_user_session_created_id_idx
    ON ai_usage (user_id, agent_session_id, created_at DESC, id DESC)
    WHERE agent_session_id IS NOT NULL;
