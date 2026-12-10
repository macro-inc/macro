-- no-transaction
-- A parent session's subagent runs, oldest first. Partial: only runs carry a parent.
-- Built CONCURRENTLY so session writes continue. An interrupted build can leave the
-- index invalid; drop it CONCURRENTLY and rerun.
CREATE INDEX CONCURRENTLY IF NOT EXISTS agent_session_parent_session_idx
    ON agent_session (parent_session_id, created_at)
    WHERE parent_session_id IS NOT NULL;
