SET LOCAL lock_timeout = '2s';
SET LOCAL statement_timeout = '5s';

-- When the row was last armed for the drain: inserted, or re-armed by a sync,
-- the reaper, a retried import or a returned delivery. The drain publishes in
-- this order, so a row re-armed now waits behind every row armed before it,
-- never behind rows merely created before it. Rows from before this column
-- read the time it was added. now() is evaluated once here, so adding the
-- column does not rewrite the table.
ALTER TABLE calendar_sync_outbox
    ADD COLUMN armed_at timestamptz NOT NULL DEFAULT now(),
    -- Armed by a routine re-sync of an account that already synced. A first
    -- import or a retry someone is waiting on is false and publishes first.
    ADD COLUMN routine boolean NOT NULL DEFAULT false;
