-- Kept in its own short transaction so email_links is never locked alongside
-- index builds or team/team_user FK swaps. crm_email_backfill_outbox is empty
-- in prod/dev and indexed on mailbox_link_id.
SET LOCAL lock_timeout = '5s';
SET LOCAL statement_timeout = '30s';

ALTER TABLE crm_email_backfill_outbox
    ADD CONSTRAINT crm_email_backfill_outbox_mailbox_link_fkey
        FOREIGN KEY (mailbox_link_id) REFERENCES email_links(id) ON DELETE CASCADE;
