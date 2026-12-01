-- no-transaction
-- A session's usage in time order. Routine usage reads a run's Ask AI turns
-- (its session's rows up to 30 seconds after the run ended) as a range of
-- this index, so follow-up chat in the same conversation is never read, and
-- a run's breakdown stops at its budget in time order. It serves every
-- lookup by session, so the next migration drops
-- ai_usage_agent_session_id_idx. Built CONCURRENTLY so completions keep
-- writing. No IF NOT EXISTS: a rerun after an interrupted build fails here
-- instead of dropping the old index while this one is unusable. Check
-- `SELECT indisvalid FROM pg_index WHERE indexrelid =
-- to_regclass('ai_usage_agent_session_created_idx')`, and if false run
-- `DROP INDEX CONCURRENTLY ai_usage_agent_session_created_idx` before
-- retrying.
CREATE INDEX CONCURRENTLY ai_usage_agent_session_created_idx
    ON ai_usage (agent_session_id, created_at)
    WHERE agent_session_id IS NOT NULL;
