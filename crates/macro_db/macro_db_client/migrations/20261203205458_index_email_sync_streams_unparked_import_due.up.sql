-- no-transaction
-- A separate window for initial imports keeps their head start bounded.
-- Built CONCURRENTLY, as the file's only statement, so writers keep running.
-- An interrupted build leaves an INVALID index that IF NOT EXISTS skips; drop
-- it (`DROP INDEX CONCURRENTLY email_sync_streams_unparked_import_due`) before retrying.
CREATE INDEX CONCURRENTLY IF NOT EXISTS email_sync_streams_unparked_import_due
    ON email_sync_streams (provider, (GREATEST(next_run_at, COALESCE(provider_retry_at, '-infinity'::timestamptz), COALESCE(lease_until, '-infinity'::timestamptz))), id)
    WHERE parked_at IS NULL AND kind = 'mail_folder' AND NOT initial_complete;
