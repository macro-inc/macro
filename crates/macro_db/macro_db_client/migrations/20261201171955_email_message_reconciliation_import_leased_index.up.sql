-- no-transaction
-- Finds the mailboxes whose import reads hold every import slot the
-- Microsoft request gate gives a mailbox, so a message claim passes over
-- them (`claim_message`). Only rows being read carry a lease, so this index
-- holds a few entries. The predicate must match the query's.
-- Single statement: CONCURRENTLY forbids the implicit transaction of a
-- batch. No IF NOT EXISTS, so an INVALID index left by an interrupted build
-- fails the next run instead of passing: drop it by hand and run again.
-- Check with:
--   SELECT indexrelid::regclass FROM pg_index WHERE NOT indisvalid;
CREATE INDEX CONCURRENTLY email_message_reconciliation_import_leased
    ON email_message_reconciliation (link_id)
    WHERE is_import AND lease_id IS NOT NULL;
