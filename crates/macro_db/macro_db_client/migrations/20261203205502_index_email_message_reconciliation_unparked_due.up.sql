-- no-transaction
-- Per-provider reconciliation claims; a held lease leaves the range.
-- Built CONCURRENTLY, as the file's only statement, so writers keep running.
-- An interrupted build leaves an INVALID index that IF NOT EXISTS skips; drop
-- it (`DROP INDEX CONCURRENTLY email_message_reconciliation_unparked_due`) before retrying.
CREATE INDEX CONCURRENTLY IF NOT EXISTS email_message_reconciliation_unparked_due
    ON email_message_reconciliation (
        provider,
        is_import,
        (GREATEST(available_at, COALESCE(lease_until, '-infinity'::timestamptz))),
        link_id,
        generation,
        provider_id
    )
    WHERE parked_at IS NULL;
