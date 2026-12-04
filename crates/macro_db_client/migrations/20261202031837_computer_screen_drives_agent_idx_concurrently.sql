-- no-transaction
-- Finds the take-overs of agents' computers that started or ended since a
-- moment, for the teammate work log (`agent_drives_since`). Partial: only
-- agents' drives have an agent. Built CONCURRENTLY so drives keep writing. IF
-- NOT EXISTS does not repair an INVALID index left by an interrupted build:
-- check `SELECT indisvalid FROM pg_index WHERE indexrelid =
-- to_regclass('computer_screen_drives_agent_last_seen_idx')`, and if false run
-- `DROP INDEX CONCURRENTLY computer_screen_drives_agent_last_seen_idx` before
-- retrying.
CREATE INDEX CONCURRENTLY IF NOT EXISTS computer_screen_drives_agent_last_seen_idx
    ON computer_screen_drives ((GREATEST(started_at, ended_at)))
    WHERE agent_user_id IS NOT NULL;
