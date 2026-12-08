-- no-transaction
-- Counted-only keyset-paginated user ledger queries (GET /ai-usage/ledger
-- with counted_only=true) filter by user_id, count_usage = TRUE, and
-- created_at range, and sort by (created_at DESC, id DESC) with a
-- (created_at, id) < ($before_at, $before_id) cursor. The older
-- ai_usage_counted_user_created_at_idx omits id, so heavy tie groups at one
-- timestamp could not stop at LIMIT without scanning every tied row.
-- Keep ai_usage_counted_user_created_at_idx in place for rolling deploy
-- safety; it can be dropped in a follow-up migration after deploy.
-- Must stay a single statement: sqlx sends no-transaction migrations as one
-- simple-query batch, and a multi-statement batch gets an implicit
-- transaction, which CONCURRENTLY forbids. If an interrupted deploy leaves an
-- INVALID index behind, IF NOT EXISTS will not rebuild it -- drop it by hand
-- and re-run. Check with:
--   SELECT indexrelid::regclass FROM pg_index WHERE NOT indisvalid;
-- Rollback: DROP INDEX CONCURRENTLY IF EXISTS ai_usage_counted_user_created_id_idx;
CREATE INDEX CONCURRENTLY IF NOT EXISTS ai_usage_counted_user_created_id_idx
    ON ai_usage (user_id, created_at DESC, id DESC)
    WHERE count_usage = TRUE;
