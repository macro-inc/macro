-- no-transaction
-- Billing sums a teammate's runtime minutes over a period. Only runtime
-- entries are indexed, and the billing reads repeat the predicate verbatim.
-- Built CONCURRENTLY so time entry writes keep going while it builds. Must
-- stay a single statement: CONCURRENTLY cannot run inside a transaction. IF NOT
-- EXISTS does not repair an INVALID index left by an interrupted build: check
-- `SELECT indisvalid FROM pg_index WHERE indexrelid =
-- to_regclass('time_entry_runtime_user_date')`, and if false run
-- `DROP INDEX CONCURRENTLY time_entry_runtime_user_date` before retrying.
CREATE INDEX CONCURRENTLY IF NOT EXISTS time_entry_runtime_user_date
    ON time_entry (user_id, entry_date)
    INCLUDE (minutes, wake_id)
    WHERE source = 'runtime';
