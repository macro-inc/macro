-- no-transaction
-- Keep this a single statement: SQLx batches would create an implicit transaction.
-- Lets the lifecycle claim and ready_for_delete check a link for blocking or unknown
-- effects without scanning gmail_history rows. If interrupted, drop the INVALID index
-- concurrently before retrying.
CREATE INDEX CONCURRENTLY email_mailbox_lifecycle_outbox_prerequisite_links
    ON email_mailbox_lifecycle_outbox (link_id)
    WHERE ((payload ->> 'kind') = 'gmail_history') IS FALSE
        AND (payload ->> 'kind') NOT IN (
            'delete_mailbox',
            'gmail_backfill',
            'access_removed'
        );
