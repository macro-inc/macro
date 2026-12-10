-- Swap crm_email_backfill_outbox's primary key from (team_id, user_id) to
-- (team_id, mailbox_link_id) using the pre-built unique index from
-- 20261208123033_crm_multi_inbox_schema_foundation.
--
-- Confined to a single table with a bounded lock_timeout so it cannot form a
-- multi-table deadlock cycle with stop_sharing (consent -> outbox) or outbox
-- workers (outbox -> consent). Requires Step 2a (#14801) deployed first.
SET LOCAL lock_timeout = '5s';

ALTER TABLE crm_email_backfill_outbox
    DROP CONSTRAINT crm_email_backfill_outbox_pkey,
    ADD CONSTRAINT crm_email_backfill_outbox_pkey
        PRIMARY KEY USING INDEX crm_email_backfill_outbox_team_link_uidx;
