-- no-transaction
-- The guest command retention sweep walks finished commands oldest outcome
-- first (`outcome_at < $cutoff ORDER BY outcome_at LIMIT $batch`); the
-- existing (computer_id, outcome_at) index leads with the computer, so it
-- cannot serve that scan.
-- Must stay a single statement: sqlx sends no-transaction migrations as one
-- simple-query batch, and a multi-statement batch gets an implicit
-- transaction, which CONCURRENTLY forbids. If an interrupted deploy leaves an
-- INVALID index behind, IF NOT EXISTS will not rebuild it -- drop it by hand
-- and re-run. Check with:
--   SELECT indexrelid::regclass FROM pg_index WHERE NOT indisvalid;
-- Rollback: DROP INDEX CONCURRENTLY IF EXISTS hosted_runtime_guest_command_outcome_at_idx;
CREATE INDEX CONCURRENTLY IF NOT EXISTS hosted_runtime_guest_command_outcome_at_idx
    ON hosted_runtime_guest_command (outcome_at);
