-- no-transaction
-- Finds a team's work log rows, which a deleted team cascades to. Built
-- CONCURRENTLY so the log keeps writing. IF NOT EXISTS does not repair an
-- INVALID index left by an interrupted build: check `SELECT indisvalid FROM
-- pg_index WHERE indexrelid = to_regclass('teammate_work_log_team_idx')`,
-- and if false run `DROP INDEX CONCURRENTLY teammate_work_log_team_idx`
-- before retrying.
CREATE INDEX CONCURRENTLY IF NOT EXISTS teammate_work_log_team_idx
    ON teammate_work_log (team_id);
