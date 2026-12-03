-- no-transaction
-- Finds one agent teammate's usage over a period (its Costs read). Partial: only agents'
-- calls have it. Built CONCURRENTLY so completions keep writing. IF NOT
-- EXISTS does not repair an INVALID index left by an interrupted build: check
-- `SELECT indisvalid FROM pg_index WHERE indexrelid =
-- to_regclass('ai_usage_agent_user_id_created_at_idx')`, and if false run
-- `DROP INDEX CONCURRENTLY ai_usage_agent_user_id_created_at_idx` before
-- retrying.
CREATE INDEX CONCURRENTLY IF NOT EXISTS ai_usage_agent_user_id_created_at_idx
    ON ai_usage (agent_user_id, created_at)
    WHERE agent_user_id IS NOT NULL;
