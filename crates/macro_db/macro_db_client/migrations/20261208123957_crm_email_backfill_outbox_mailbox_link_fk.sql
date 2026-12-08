-- Kept in its own short transaction so email_links is never locked alongside
-- index builds or team/team_user FK swaps. crm_email_backfill_outbox is empty
-- in prod/dev and indexed on mailbox_link_id.
SET LOCAL lock_timeout = '5s';
SET LOCAL statement_timeout = '30s';

-- Lock parent then child in the same SHARE ROW EXCLUSIVE mode that
-- ADD CONSTRAINT ... FOREIGN KEY takes on both tables (keeping SELECT reads on
-- email_links unblocked and matching parent-before-child runtime lock order),
-- then prune any outbox row orphaned by a mailbox purge committing between the
-- foundation migration and this FK.
LOCK TABLE email_links IN SHARE ROW EXCLUSIVE MODE;
LOCK TABLE crm_email_backfill_outbox IN SHARE ROW EXCLUSIVE MODE;

DELETE FROM crm_email_backfill_outbox o
WHERE NOT EXISTS (
    SELECT 1 FROM email_links l WHERE l.id = o.mailbox_link_id
);

ALTER TABLE crm_email_backfill_outbox
    ADD CONSTRAINT crm_email_backfill_outbox_mailbox_link_fkey
        FOREIGN KEY (mailbox_link_id) REFERENCES email_links(id) ON DELETE CASCADE;
