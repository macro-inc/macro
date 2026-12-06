-- no-transaction
-- Finds the mailboxes whose import run started in the last minutes, whose
-- messages a message claim reads ahead of older imports (`claim_message`).
-- Only a running import's folder catalog matches, so this index is small;
-- without it the claim reads every mailbox's catalog. The predicate must
-- match the query's.
-- Single statement: CONCURRENTLY forbids the implicit transaction of a
-- batch. No IF NOT EXISTS, so an INVALID index left by an interrupted build
-- fails the next run instead of passing: drop it by hand and run again.
-- Check with:
--   SELECT indexrelid::regclass FROM pg_index WHERE NOT indisvalid;
CREATE INDEX CONCURRENTLY email_sync_streams_running_imports
    ON email_sync_streams (import_started_at)
    WHERE kind = 'folder_catalog' AND import_completed_at IS NULL;
