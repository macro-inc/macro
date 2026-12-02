-- no-transaction
-- The calendar outbox drain's order: first imports before routine re-syncs,
-- then by when each row was armed. Only unpublished rows are indexed, and the
-- drain repeats the predicate and the order verbatim.
-- Built CONCURRENTLY so the scheduler and grant application keep writing the
-- table. Must stay a single statement: CONCURRENTLY cannot run inside a
-- transaction. IF NOT EXISTS does not repair an INVALID index left by an
-- interrupted build: check `SELECT indisvalid FROM pg_index WHERE indexrelid =
-- to_regclass('calendar_sync_outbox_armed_idx')`, and if false run
-- `DROP INDEX CONCURRENTLY calendar_sync_outbox_armed_idx` before retrying.
CREATE INDEX CONCURRENTLY IF NOT EXISTS calendar_sync_outbox_armed_idx
    ON calendar_sync_outbox (routine, armed_at, id)
    WHERE published_at IS NULL;
