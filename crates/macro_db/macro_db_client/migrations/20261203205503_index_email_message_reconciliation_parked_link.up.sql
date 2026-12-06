-- no-transaction
-- Next-link discovery and bounded unpark read one mailbox's parked rows.
-- Built CONCURRENTLY, as the file's only statement, so writers keep running.
-- An interrupted build leaves an INVALID index that IF NOT EXISTS skips; drop
-- it (`DROP INDEX CONCURRENTLY email_message_reconciliation_parked_link`) before retrying.
CREATE INDEX CONCURRENTLY IF NOT EXISTS email_message_reconciliation_parked_link
    ON email_message_reconciliation (link_id, generation, provider_id)
    WHERE parked_at IS NOT NULL;
