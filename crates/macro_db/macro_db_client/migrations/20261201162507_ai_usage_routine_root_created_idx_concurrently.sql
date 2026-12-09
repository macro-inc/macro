-- no-transaction
-- Sums a routine's usage, its sub-routines' included, over a time window.
-- A sub-routine's own usage has its own index,
-- ai_usage_sub_routine_created_idx. Partial: most usage is not a routine's.
-- Built CONCURRENTLY so completions keep writing. IF NOT EXISTS does not
-- repair an INVALID index left by an interrupted build: check `SELECT
-- indisvalid FROM pg_index WHERE indexrelid =
-- to_regclass('ai_usage_routine_root_created_idx')`, and if false run
-- `DROP INDEX CONCURRENTLY ai_usage_routine_root_created_idx` before
-- retrying.
CREATE INDEX CONCURRENTLY IF NOT EXISTS ai_usage_routine_root_created_idx
    ON ai_usage (routine_root_id, created_at DESC)
    WHERE routine_root_id IS NOT NULL;
