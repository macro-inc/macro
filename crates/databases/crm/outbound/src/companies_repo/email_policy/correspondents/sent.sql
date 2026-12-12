-- The mailbox's newest sent messages in the window, then their recipients.
-- The newest recipients are also checked for a reply in the window, which the
-- received side's thread walk may not reach. Withheld threads and threads the
-- owner kept out of CRM (crm_email_thread_excluded, which also follows copies of
-- the conversation in the owner's other mailboxes) are left out on both sides.
-- The check runs per thread behind OFFSET 0, never as a join over exclusions.
WITH sent AS MATERIALIZED (
    SELECT id, thread_id, internal_date_ts
    FROM email_messages
    WHERE link_id = $1 AND is_sent AND NOT is_draft AND internal_date_ts >= $2
    ORDER BY internal_date_ts DESC
    LIMIT $3
), kept AS MATERIALIZED (
    SELECT th.thread_id
    FROM (SELECT DISTINCT thread_id FROM sent) th
    JOIN LATERAL (
        SELECT hidden_reason FROM email_threads WHERE id = th.thread_id OFFSET 0
    ) t ON t.hidden_reason IS NULL
    CROSS JOIN LATERAL (
        SELECT crm_email_thread_excluded($5, $6, $1, th.thread_id) AS kept_out
        OFFSET 0
    ) x
    WHERE NOT x.kept_out
), eligible AS MATERIALIZED (
    SELECT s.id, s.internal_date_ts
    FROM sent s
    JOIN kept k ON k.thread_id = s.thread_id
), recipients AS MATERIALIZED (
    SELECT r.contact_id,
           (array_agg(r.name ORDER BY e.internal_date_ts DESC)
                FILTER (WHERE r.name IS NOT NULL))[1] AS name,
           count(DISTINCT e.id) AS messages,
           max(e.internal_date_ts) AS last_at
    FROM eligible e
    CROSS JOIN LATERAL (
        SELECT contact_id, name FROM email_message_recipients
        WHERE message_id = e.id
        ORDER BY contact_id
        LIMIT $4
    ) r
    GROUP BY r.contact_id
), ranked AS MATERIALIZED (
    SELECT *, row_number() OVER (ORDER BY last_at DESC, contact_id) AS rank
    FROM recipients
)
SELECT lower(c.email_address) AS "email!",
       (array_agg(COALESCE(rc.name, c.name) ORDER BY rc.last_at DESC)
            FILTER (WHERE COALESCE(rc.name, c.name) IS NOT NULL))[1] AS name,
       sum(rc.messages)::bigint AS "messages!",
       max(rc.last_at) AS "last_at!",
       max(reply.at) AS reply_at,
       (array_agg(reply.id ORDER BY reply.at DESC) FILTER (WHERE reply.id IS NOT NULL))[1]
           AS reply_message
FROM ranked rc
JOIN LATERAL (
    SELECT email_address, name FROM email_contacts WHERE id = rc.contact_id OFFSET 0
) c ON TRUE
LEFT JOIN LATERAL (
    SELECT m.id, m.at
    FROM (
        SELECT id, thread_id, link_id, COALESCE(internal_date_ts, created_at) AS at
        FROM email_messages
        WHERE from_contact_id = rc.contact_id AND NOT is_sent AND NOT is_draft
          AND COALESCE(internal_date_ts, created_at) >= $2
        ORDER BY COALESCE(internal_date_ts, created_at) DESC
        LIMIT $8
    ) m
    JOIN LATERAL (
        SELECT hidden_reason FROM email_threads WHERE id = m.thread_id OFFSET 0
    ) t ON t.hidden_reason IS NULL
    CROSS JOIN LATERAL (
        SELECT crm_email_thread_excluded($5, $6, $1, m.thread_id) AS kept_out
        OFFSET 0
    ) x
    WHERE rc.rank <= $7 AND m.link_id = $1 AND NOT x.kept_out
    ORDER BY m.at DESC
    LIMIT 1
) reply ON TRUE
GROUP BY lower(c.email_address)
