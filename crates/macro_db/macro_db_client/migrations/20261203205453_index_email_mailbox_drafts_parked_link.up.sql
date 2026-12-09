-- no-transaction
-- Shared unpark sweep and per-link recovery read one mailbox's parked drafts.
-- Built CONCURRENTLY, as the file's only statement, so writers keep running.
-- An interrupted build leaves an INVALID index that IF NOT EXISTS skips; drop
-- it (`DROP INDEX CONCURRENTLY email_mailbox_drafts_parked_link`) before retrying.
CREATE INDEX CONCURRENTLY IF NOT EXISTS email_mailbox_drafts_parked_link
    ON email_mailbox_drafts (link_id, generation, message_id)
    WHERE parked_at IS NOT NULL;
