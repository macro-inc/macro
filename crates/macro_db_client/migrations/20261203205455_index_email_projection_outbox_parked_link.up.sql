-- no-transaction
-- Unpark sweep reads one mailbox's parked projections in FIFO order.
-- Built CONCURRENTLY, as the file's only statement, so writers keep running.
-- An interrupted build leaves an INVALID index that IF NOT EXISTS skips; drop
-- it (`DROP INDEX CONCURRENTLY email_projection_outbox_parked_link`) before retrying.
CREATE INDEX CONCURRENTLY IF NOT EXISTS email_projection_outbox_parked_link
    ON email_projection_outbox (link_id, seq NULLS FIRST, id)
    WHERE parked_at IS NOT NULL;
