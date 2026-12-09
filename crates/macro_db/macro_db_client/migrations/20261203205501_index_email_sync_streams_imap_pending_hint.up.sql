-- no-transaction
-- Idle catch-up scans only unconsumed IMAP notification hints.
-- Built CONCURRENTLY, as the file's only statement, so writers keep running.
-- An interrupted build leaves an INVALID index that IF NOT EXISTS skips; drop
-- it (`DROP INDEX CONCURRENTLY email_sync_streams_imap_pending_hint`) before retrying.
CREATE INDEX CONCURRENTLY IF NOT EXISTS email_sync_streams_imap_pending_hint
    ON email_sync_streams (id)
    WHERE provider = 'IMAP'
        AND kind IN ('folder_catalog', 'mail_folder')
        AND notification_revision > leased_notification_revision;
