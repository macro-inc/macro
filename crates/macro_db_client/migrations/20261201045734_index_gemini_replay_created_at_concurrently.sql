-- no-transaction
-- Retention deletes expired replay state oldest first, a batch per save, by
-- created_at alone. Session reads and per-session pruning use the primary key.
-- Built CONCURRENTLY so every Gemini turn keeps saving. Must stay a single
-- statement: CONCURRENTLY cannot run inside a transaction. IF NOT EXISTS does
-- not repair an INVALID index left by an interrupted build: check `SELECT
-- indisvalid FROM pg_index WHERE indexrelid =
-- to_regclass('agent_session_gemini_4_replay_created_at_idx')`, and if false
-- run `DROP INDEX CONCURRENTLY agent_session_gemini_4_replay_created_at_idx`
-- before retrying.
CREATE INDEX CONCURRENTLY IF NOT EXISTS agent_session_gemini_4_replay_created_at_idx
    ON agent_session_gemini_4_replay (created_at);
