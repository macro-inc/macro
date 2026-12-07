-- no-transaction
-- A teammate polls for requests to revert its self changes
-- (`revert_requests` in crates/teammate_work_log's outbound/pg_work_log.rs).
-- By the log's index alone each poll would read the teammate's whole work
-- log to find the few requests; this holds only them, in the poll's order.
--
-- Must stay a single statement: sqlx sends no-transaction migrations as one
-- simple-query batch, and CONCURRENTLY cannot run inside a transaction. It
-- comes after the migration that adds 'revert_requested', since a new enum
-- value can't be used in the transaction that adds it. No IF NOT EXISTS: if
-- an interrupted build leaves an INVALID index, the next run fails on it
-- instead of recording success. Check with
--   SELECT indexrelid::regclass FROM pg_index WHERE NOT indisvalid;
-- and drop it with DROP INDEX CONCURRENTLY before running this again.
-- Rollback: DROP INDEX CONCURRENTLY IF EXISTS teammate_work_log_revert_requests;
CREATE INDEX CONCURRENTLY teammate_work_log_revert_requests
    ON teammate_work_log (agent_user_id, occurred_at DESC, id DESC)
    WHERE kind = 'revert_requested';
