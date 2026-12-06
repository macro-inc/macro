-- no-transaction
-- The guest command retention sweep keeps each computer's newest command of
-- each capability: it deletes a command only if one of the same computer and
-- capability was sent after it, `(sent_at, id) > (...)`, looked up here.
-- Must stay a single statement: sqlx sends no-transaction migrations as one
-- simple-query batch, and a multi-statement batch gets an implicit
-- transaction, which CONCURRENTLY forbids. If an interrupted deploy leaves an
-- INVALID index behind, IF NOT EXISTS will not rebuild it -- drop it by hand
-- and re-run. Check with:
--   SELECT indexrelid::regclass FROM pg_index WHERE NOT indisvalid;
-- Rollback: DROP INDEX CONCURRENTLY IF EXISTS hosted_runtime_guest_command_kind_sent_idx;
CREATE INDEX CONCURRENTLY IF NOT EXISTS hosted_runtime_guest_command_kind_sent_idx
    ON hosted_runtime_guest_command (computer_id, capability, sent_at, id);
