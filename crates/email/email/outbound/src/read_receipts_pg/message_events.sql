WITH target AS MATERIALIZED (
    SELECT id FROM email_messages
    WHERE id = $1 AND thread_id = $2 AND is_sent
)
SELECT COALESCE(NULLIF(concat_ws(' ', info.first_name, info.last_name), ''), reader.email) AS "reader_name?",
    e.id, e.message_id, e.observed_at, e.user_id,
    e.device AS "device: ReadReceiptDevice", e.source AS "source: ReadReceiptSource"
FROM target
CROSS JOIN LATERAL (
    SELECT id, message_id, observed_at, user_id, device, source
    FROM email_message_read_receipt_events
    WHERE message_id = target.id
      AND (observed_at, id) < (COALESCE($3, 'infinity'::timestamptz), COALESCE($4, 'ffffffff-ffff-ffff-ffff-ffffffffffff'::uuid))
    ORDER BY observed_at DESC, id DESC LIMIT $5
) e
LEFT JOIN macro_user reader ON reader.id = e.user_id
LEFT JOIN macro_user_info info ON info.macro_user_id = e.user_id
ORDER BY e.observed_at DESC, e.id DESC
