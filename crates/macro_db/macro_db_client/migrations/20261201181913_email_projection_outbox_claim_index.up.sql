-- no-transaction
-- The projection claim's order (`claim_projection`): every event that is not
-- an import's message first, then import messages, each in the order they
-- came due, so new mail's projection never waits behind an import's backlog.
-- Whether an event is an import message is read from its payload, which
-- every writer already sets, so no column or writer changes. The expression
-- must match the query's.
-- Single statement: CONCURRENTLY forbids the implicit transaction of a
-- batch. No IF NOT EXISTS, so an INVALID index left by an interrupted build
-- fails the next run instead of passing: drop it by hand and run again.
-- Check with:
--   SELECT indexrelid::regclass FROM pg_index WHERE NOT indisvalid;
CREATE INDEX CONCURRENTLY email_projection_outbox_claim
    ON email_projection_outbox ((COALESCE(payload->>'is_import' = 'true', false)), available_at, id);
