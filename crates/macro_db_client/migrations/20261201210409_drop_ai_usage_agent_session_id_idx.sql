-- no-transaction
-- ai_usage_agent_session_created_idx (the previous migration) leads with the
-- session and has the same predicate, so it serves every lookup this index
-- did. CONCURRENTLY so completions keep writing while it is dropped.
DROP INDEX CONCURRENTLY IF EXISTS ai_usage_agent_session_id_idx;
