-- no-transaction
-- Draft claims in due order: native lanes look up their provider, rows written before routing look up provider IS NULL.
-- Built CONCURRENTLY, as the file's only statement, so writers keep running.
-- An interrupted build leaves an INVALID index that IF NOT EXISTS skips; drop
-- it (`DROP INDEX CONCURRENTLY email_mailbox_drafts_unparked_due`) before retrying.
CREATE INDEX CONCURRENTLY IF NOT EXISTS email_mailbox_drafts_unparked_due
    ON email_mailbox_drafts (provider, (CASE WHEN state IN ('pending', 'running', 'synced') THEN GREATEST(available_at, COALESCE(lease_until, '-infinity'::timestamptz), COALESCE(blocked_until, '-infinity'::timestamptz)) ELSE 'infinity'::timestamptz END), message_id)
    WHERE (CASE WHEN state IN ('pending', 'running', 'synced') THEN GREATEST(available_at, COALESCE(lease_until, '-infinity'::timestamptz), COALESCE(blocked_until, '-infinity'::timestamptz)) ELSE 'infinity'::timestamptz END) < 'infinity'::timestamptz
        AND parked_at IS NULL;
