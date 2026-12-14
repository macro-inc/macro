-- Keep a popular reader's stale histogram from choosing a table scan for EXISTS.
WITH target AS MATERIALIZED (
    SELECT $1::uuid AS message_id, $2::uuid AS user_id, $3::timestamptz AS after OFFSET 0
)
SELECT EXISTS (
    SELECT 1 FROM target
    CROSS JOIN LATERAL (
        SELECT 1 FROM email_message_read_receipt_events event
        WHERE event.message_id = target.message_id AND event.user_id = target.user_id
          AND event.observed_at > target.after
        ORDER BY event.observed_at DESC LIMIT 1 OFFSET 0
    ) recent
) AS "exists!"
