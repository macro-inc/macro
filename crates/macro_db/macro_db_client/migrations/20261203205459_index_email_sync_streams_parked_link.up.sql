-- no-transaction
-- One prefix probe skips a parked mailbox regardless of its folder count.
-- Built CONCURRENTLY, as the file's only statement, so writers keep running.
-- An interrupted build leaves an INVALID index that IF NOT EXISTS skips; drop
-- it (`DROP INDEX CONCURRENTLY email_sync_streams_parked_link`) before retrying.
CREATE INDEX CONCURRENTLY IF NOT EXISTS email_sync_streams_parked_link
    ON email_sync_streams (link_id, generation, kind, id)
    WHERE parked_at IS NOT NULL;
