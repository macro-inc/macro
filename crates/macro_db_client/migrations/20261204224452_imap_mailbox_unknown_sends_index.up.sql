-- no-transaction
-- Sends whose SMTP outcome stayed Unknown, for the aged-send backlog the IMAP
-- catch-up job reports. Built CONCURRENTLY, as the file's only statement, so
-- writers keep running. An interrupted build leaves an INVALID index that IF
-- NOT EXISTS skips; drop it (`DROP INDEX CONCURRENTLY email_mailbox_drafts_unknown`)
-- before retrying.
CREATE INDEX CONCURRENTLY IF NOT EXISTS email_mailbox_drafts_unknown
    ON email_mailbox_drafts (updated_at)
    WHERE state = 'unknown';
