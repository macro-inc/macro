-- Repeats `email_mailbox_lifecycle_outbox_prerequisite_links_v2`'s partial predicate
-- literally so Postgres probes only non-history, potentially blocking or unknown rows
-- for the link, using `email_mailbox_lifecycle_outbox_claim_v2`'s expression statistics.
SELECT
    EXISTS (
        SELECT
            1
        FROM
            email_links l
        WHERE
            l.id = $1
            AND NOT l.is_sync_active
            AND l.disconnect_requested_at IS NOT NULL
            AND NOT EXISTS (
                SELECT
                    1
                FROM
                    email_mailbox_lifecycle_outbox o
                WHERE
                    o.link_id = l.id
                    AND ((o.payload ->> 'kind') IN ('gmail_history', 'gmail_history_batch')) IS FALSE
                    AND o.payload ->> 'kind' NOT IN (
                        'delete_mailbox',
                        'gmail_backfill',
                        'access_removed'
                    )
                    AND (o.payload ->> 'kind' IN (
                            'cleanup_microsoft_watches',
                            'revoke_microsoft_grant',
                            'disconnect_imap'
                        )
                        OR NOT o.payload ->> 'kind' = ANY ($2::text[])))) AS "ready!"
