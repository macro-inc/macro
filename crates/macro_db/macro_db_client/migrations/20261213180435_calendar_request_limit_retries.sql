-- no-transaction
-- If an interrupted build leaves an INVALID index, run
-- DROP INDEX CONCURRENTLY calendar_backfill_jobs_request_limit_idx before retrying.
CREATE INDEX CONCURRENTLY calendar_backfill_jobs_request_limit_idx
    ON calendar_backfill_jobs (((cursor ->> 'request_limit_retry_at')::bigint), id)
    WHERE kind = 'google_calendar' AND status = 'failed' AND cursor ? 'request_limit_retry_at';
