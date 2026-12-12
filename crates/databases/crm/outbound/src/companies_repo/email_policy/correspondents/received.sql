-- The mailbox's newest non-spam threads in the window, then each thread's
-- newest inbound messages. Withheld threads and threads the owner kept out of
-- CRM (crm_email_thread_excluded, per thread behind OFFSET 0) are left out.
-- The thread cap applies before those filters.
WITH threads AS MATERIALIZED (
    SELECT t.id
    FROM (
        SELECT id, hidden_reason, has_received_mail, latest_non_spam_message_ts
        FROM email_threads
        WHERE link_id = $1 AND COALESCE(latest_non_spam_message_ts, updated_at) >= $2
        ORDER BY COALESCE(latest_non_spam_message_ts, updated_at) DESC, id DESC
        LIMIT $3
    ) t
    CROSS JOIN LATERAL (
        SELECT crm_email_thread_excluded($5, $6, $1, t.id) AS kept_out
        OFFSET 0
    ) x
    WHERE t.hidden_reason IS NULL AND t.has_received_mail
      AND t.latest_non_spam_message_ts IS NOT NULL AND NOT x.kept_out
), inbound AS MATERIALIZED (
    SELECT m.id, m.from_contact_id, m.from_name, m.at
    FROM threads t
    CROSS JOIN LATERAL (
        SELECT id, from_contact_id, from_name, is_sent, is_draft,
               COALESCE(internal_date_ts, created_at) AS at
        FROM email_messages
        WHERE thread_id = t.id AND COALESCE(internal_date_ts, created_at) >= $2
        ORDER BY COALESCE(internal_date_ts, created_at) DESC
        LIMIT $4
    ) m
    WHERE NOT m.is_sent AND NOT m.is_draft AND m.from_contact_id IS NOT NULL
)
SELECT lower(c.email_address) AS "email!",
       (array_agg(COALESCE(i.from_name, c.name) ORDER BY i.at DESC)
            FILTER (WHERE COALESCE(i.from_name, c.name) IS NOT NULL))[1] AS name,
       count(*) AS "messages!",
       max(i.at) AS "last_at!",
       (array_agg(i.id ORDER BY i.at DESC))[1] AS "latest_message!"
FROM inbound i
JOIN LATERAL (
    SELECT email_address, name FROM email_contacts WHERE id = i.from_contact_id OFFSET 0
) c ON TRUE
GROUP BY lower(c.email_address)
