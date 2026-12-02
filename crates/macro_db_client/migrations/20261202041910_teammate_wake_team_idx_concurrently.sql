-- no-transaction
-- A team's teammates over a month, removed ones included (the spending
-- limits' team count). Built CONCURRENTLY so wakes keep stamping. IF NOT
-- EXISTS does not repair an INVALID index left by an interrupted build:
-- check `SELECT indisvalid FROM pg_index WHERE indexrelid =
-- to_regclass('teammate_wake_team')`, and if false run `DROP INDEX
-- CONCURRENTLY teammate_wake_team` before retrying.
CREATE INDEX CONCURRENTLY IF NOT EXISTS teammate_wake_team
    ON teammate_wake (team_id, first_seen_at);
