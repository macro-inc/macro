WITH page AS MATERIALIZED (
    SELECT activity.thread_id, activity.link_id, activity.event_id, activity.observed_at
    FROM unnest($1::uuid[]) AS inbox(link_id)
    CROSS JOIN LATERAL (
        SELECT thread_id, link_id, event_id, observed_at
        FROM email_thread_read_receipt_activity activity
        WHERE activity.link_id = inbox.link_id
          AND (activity.observed_at, activity.event_id) <
              (COALESCE($2, 'infinity'::timestamptz), COALESCE($3, 'ffffffff-ffff-ffff-ffff-ffffffffffff'::uuid))
        ORDER BY activity.observed_at DESC, activity.event_id DESC LIMIT $4
    ) activity
    ORDER BY activity.observed_at DESC, activity.event_id DESC LIMIT $4
)
SELECT e.id, e.message_id, e.observed_at, e.user_id,
    e.device AS "device: ReadReceiptDevice", e.source AS "source: ReadReceiptSource",
    page.link_id, page.thread_id, reader.name AS "reader_name?"
FROM page
JOIN email_message_read_receipt_events e ON e.id = page.event_id
LEFT JOIN LATERAL (
    SELECT COALESCE(NULLIF(concat_ws(' ', info.first_name, info.last_name), ''), account.email) AS name
    FROM macro_user account
    LEFT JOIN macro_user_info info ON info.macro_user_id = account.id
    WHERE account.id = e.user_id OFFSET 0
) reader ON true
ORDER BY page.observed_at DESC, page.event_id DESC
