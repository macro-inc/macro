-- no-transaction
-- Finds one page of routine runs' usage rows. Partial: most usage is not a
-- routine's. Built CONCURRENTLY so completions keep writing. IF NOT EXISTS
-- does not repair an INVALID index left by an interrupted build: check
-- `SELECT indisvalid FROM pg_index WHERE indexrelid =
-- to_regclass('ai_usage_routine_run_id_idx')`, and if false run
-- `DROP INDEX CONCURRENTLY ai_usage_routine_run_id_idx` before retrying.
CREATE INDEX CONCURRENTLY IF NOT EXISTS ai_usage_routine_run_id_idx
    ON ai_usage (routine_run_id)
    WHERE routine_run_id IS NOT NULL;
