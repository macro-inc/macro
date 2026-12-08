-- Kept in its own short transaction so email_links is never locked alongside
-- index builds or team/team_user FK swaps. crm_email_backfill_outbox is empty
-- in prod/dev and indexed on mailbox_link_id.
SET LOCAL lock_timeout = '5s';
SET LOCAL statement_timeout = '30s';

-- Lock parent then child in the same SHARE ROW EXCLUSIVE mode that
-- ADD CONSTRAINT ... FOREIGN KEY takes on both tables (keeping SELECT reads on
-- email_links unblocked and matching parent-before-child runtime lock order),
-- repoint any legacy (link_id IS NULL) outbox row whose mailbox_link_id is stale
-- or missing to the member's live consent/primary link, then prune only dead
-- orphans whose mailbox link no longer exists before adding the FK.
LOCK TABLE email_links IN SHARE ROW EXCLUSIVE MODE;
LOCK TABLE crm_email_backfill_outbox IN SHARE ROW EXCLUSIVE MODE;

WITH resolved AS (
    SELECT
        o.ctid AS row_id,
        o.team_id,
        COALESCE(
            (SELECT c.link_id
             FROM crm_email_consent c
             JOIN email_links l ON l.id = c.link_id
             WHERE c.team_id = o.team_id AND c.user_id = o.user_id
             ORDER BY l.is_primary DESC, (l.deleting_at IS NOT NULL), c.updated_at DESC, c.link_id
             LIMIT 1),
            (SELECT l.id
             FROM email_links l
             WHERE l.macro_id = o.user_id AND l.is_primary
             ORDER BY (l.deleting_at IS NOT NULL), l.id
             LIMIT 1)
        ) AS live_link_id
    FROM crm_email_backfill_outbox o
    WHERE o.link_id IS NULL
)
UPDATE crm_email_backfill_outbox o
SET mailbox_link_id = r.live_link_id
FROM resolved r
WHERE o.ctid = r.row_id
  AND r.live_link_id IS NOT NULL
  AND o.mailbox_link_id IS DISTINCT FROM r.live_link_id
  AND NOT EXISTS (
      SELECT 1 FROM crm_email_backfill_outbox existing
      WHERE existing.team_id = r.team_id
        AND existing.mailbox_link_id = r.live_link_id
  );

DELETE FROM crm_email_backfill_outbox o
WHERE NOT EXISTS (
    SELECT 1 FROM email_links l WHERE l.id = o.mailbox_link_id
);

ALTER TABLE crm_email_backfill_outbox
    ADD CONSTRAINT crm_email_backfill_outbox_mailbox_link_fkey
        FOREIGN KEY (mailbox_link_id) REFERENCES email_links(id) ON DELETE CASCADE;
