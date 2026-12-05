-- no-transaction
-- Sums a sub-routine's own usage over a time window. Its parent's summary
-- reads it through ai_usage_routine_root_created_idx; this covers the
-- sub-routine's own page. Partial: only sub-routines' rows, a small part of
-- routine usage. Built CONCURRENTLY so completions keep writing. IF NOT
-- EXISTS does not repair an INVALID index left by an interrupted build:
-- check `SELECT indisvalid FROM pg_index WHERE indexrelid =
-- to_regclass('ai_usage_sub_routine_created_idx')`, and if false run
-- `DROP INDEX CONCURRENTLY ai_usage_sub_routine_created_idx` before
-- retrying.
CREATE INDEX CONCURRENTLY IF NOT EXISTS ai_usage_sub_routine_created_idx
    ON ai_usage (routine_id, created_at DESC)
    WHERE routine_id IS NOT NULL AND routine_root_id <> routine_id;
