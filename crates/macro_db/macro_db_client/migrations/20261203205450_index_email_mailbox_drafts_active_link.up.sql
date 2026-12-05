-- no-transaction
-- Reconnect rebinds unfinished drafts, including ones with no provider draft yet.
-- Built CONCURRENTLY, as the file's only statement, so writers keep running.
-- An interrupted build leaves an INVALID index that IF NOT EXISTS skips; drop
-- it (`DROP INDEX CONCURRENTLY email_mailbox_drafts_active_link`) before retrying.
CREATE INDEX CONCURRENTLY IF NOT EXISTS email_mailbox_drafts_active_link
    ON email_mailbox_drafts (link_id)
    WHERE state NOT IN ('sent', 'deleted');
