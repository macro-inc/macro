WITH recorded AS (
    INSERT INTO email_message_read_receipt_events (id, message_id, link_id, observed_at, device, source, user_id)
    VALUES ($1, $2, $3, $4, $5, 'macro', $6)
    RETURNING id, message_id, link_id, observed_at
)
INSERT INTO email_thread_read_receipt_activity AS activity (thread_id, link_id, event_id, observed_at)
SELECT m.thread_id, recorded.link_id, recorded.id, recorded.observed_at
FROM recorded JOIN email_messages m ON m.id = recorded.message_id
ON CONFLICT (thread_id) DO UPDATE SET event_id = EXCLUDED.event_id, observed_at = EXCLUDED.observed_at
WHERE (activity.observed_at, activity.event_id) < (EXCLUDED.observed_at, EXCLUDED.event_id)
