-- no-transaction
-- Projection claims in due order, skipping parked mailboxes: every event that
-- is not an import's message first, then import messages. The expressions must
-- match the claim's (`lock_projection_window`).
-- Built CONCURRENTLY, as the file's only statement, so writers keep running.
-- An interrupted build leaves an INVALID index that IF NOT EXISTS skips; drop
-- it (`DROP INDEX CONCURRENTLY email_projection_outbox_unparked_due`) before retrying.
CREATE INDEX CONCURRENTLY IF NOT EXISTS email_projection_outbox_unparked_due
    ON email_projection_outbox
    (
        (COALESCE(payload->>'is_import' = 'true', false)),
        GREATEST(available_at, COALESCE(blocked_until, '-infinity'::timestamptz)),
        id
    )
    WHERE parked_at IS NULL;
