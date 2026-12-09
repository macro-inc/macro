-- no-transaction
-- Per-provider stream claims; the expression serves both the due range and its order.
-- Built CONCURRENTLY, as the file's only statement, so writers keep running.
-- An interrupted build leaves an INVALID index that IF NOT EXISTS skips; drop
-- it (`DROP INDEX CONCURRENTLY email_sync_streams_unparked_due`) before retrying.
CREATE INDEX CONCURRENTLY IF NOT EXISTS email_sync_streams_unparked_due
    ON email_sync_streams (provider, kind, (GREATEST(next_run_at, COALESCE(provider_retry_at, '-infinity'::timestamptz), COALESCE(lease_until, '-infinity'::timestamptz))), id)
    WHERE parked_at IS NULL;
