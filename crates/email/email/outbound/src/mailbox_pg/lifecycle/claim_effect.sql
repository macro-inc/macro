-- Naming both values of the claim index's leading expression lets `available_at <= now()`
-- end the scan. Without it, Postgres before 18 reads every backed-off row on each poll.
-- The prerequisite predicate repeats `email_mailbox_lifecycle_outbox_prerequisite_links_v2`
-- literally, using `((... IN ('gmail_history', 'gmail_history_batch')) IS FALSE)` so
-- Postgres also matches `email_mailbox_lifecycle_outbox_claim_v2`'s expression statistics
-- instead of assuming most rows match the negated filter.
WITH candidate AS (
    SELECT
        o.id
    FROM
        email_mailbox_lifecycle_outbox o
    WHERE
        o.available_at <= now()
        AND ((o.payload ->> 'kind') IN ('gmail_history', 'gmail_history_batch')) IN (false, true)
        AND (o.lease_until IS NULL
            OR o.lease_until < now())
        AND o.payload ->> 'kind' = ANY ($2::text[])
        AND NOT EXISTS (
            SELECT
                1
            FROM
                email_mailbox_lifecycle_outbox prerequisite
            WHERE
                prerequisite.link_id = o.link_id
                AND ((prerequisite.payload ->> 'kind') IN ('gmail_history', 'gmail_history_batch')) IS FALSE
                AND prerequisite.payload ->> 'kind' NOT IN (
                    'delete_mailbox',
                    'gmail_backfill',
                    'access_removed'
                )
                AND ((o.payload ->> 'kind' = 'revoke_microsoft_grant'
                        AND prerequisite.payload ->> 'kind' = 'cleanup_microsoft_watches')
                    OR (o.payload ->> 'kind' = 'delete_mailbox'
                        AND (prerequisite.payload ->> 'kind' IN (
                                'cleanup_microsoft_watches',
                                'revoke_microsoft_grant',
                                'disconnect_imap'
                            )
                            OR NOT prerequisite.payload ->> 'kind' = ANY ($2::text[])))))
    ORDER BY
        ((o.payload ->> 'kind') IN ('gmail_history', 'gmail_history_batch')),
        o.available_at,
        o.id
    LIMIT 1
    FOR UPDATE
        OF o SKIP LOCKED
)
UPDATE
    email_mailbox_lifecycle_outbox o
SET
    lease_id = $1,
    lease_until = now() + interval '3 minutes',
    attempts = attempts + 1
FROM
    candidate c
WHERE
    o.id = c.id
RETURNING
    o.id,
    o.link_id,
    o.payload,
    o.attempts,
    GREATEST(0, EXTRACT(EPOCH FROM now() - o.created_at))::float8 AS "queued_for_secs!"
