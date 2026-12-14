WITH counted AS (UPDATE email_message_read_receipts r
            SET open_count = r.open_count + 1,
                recorded_open_count = r.recorded_open_count + 1,
                first_opened_at = COALESCE(r.first_opened_at, $2),
                last_opened_at = $2
            FROM email_messages m
            WHERE r.token = $1
              AND m.id = r.message_id
              AND m.is_sent
              AND (r.last_opened_at IS NULL OR r.last_opened_at <= $3)
            RETURNING r.message_id, m.link_id, m.thread_id), recorded AS (
            INSERT INTO email_message_read_receipt_events
                (id, message_id, link_id, observed_at, device, source)
            SELECT $4, message_id, link_id, $2, $5, $6 FROM counted
            RETURNING id, message_id, link_id, observed_at)
INSERT INTO email_thread_read_receipt_activity AS activity (thread_id, link_id, event_id, observed_at)
SELECT counted.thread_id, recorded.link_id, recorded.id, recorded.observed_at FROM recorded JOIN counted USING (message_id)
ON CONFLICT (thread_id) DO UPDATE SET event_id = EXCLUDED.event_id, observed_at = EXCLUDED.observed_at
WHERE (activity.observed_at, activity.event_id) < (EXCLUDED.observed_at, EXCLUDED.event_id)
