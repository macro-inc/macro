-- Which of these messages of the mailbox carry bulk-mail headers, by the
-- header rule Mail's focus classifier uses (email_outbound focus_pg.rs).
SELECT m.id AS "id!"
FROM unnest($2::uuid[]) AS candidate(id)
JOIN LATERAL (
    SELECT id, headers_jsonb FROM email_messages
    WHERE id = candidate.id AND link_id = $1
    OFFSET 0
) m ON TRUE
WHERE EXISTS (
    SELECT 1
    FROM jsonb_array_elements(
        CASE WHEN jsonb_typeof(m.headers_jsonb) = 'array'
             THEN m.headers_jsonb ELSE '[]'::jsonb END
    ) h
    WHERE lower(h->>'name') IN (
            'list-unsubscribe', 'list-id', 'feedback-id', 'x-sg-eid',
            'x-ses-outgoing', 'x-mailgun-tag', 'x-campaign'
        )
       OR (lower(h->>'name') = 'precedence'
           AND lower(h->>'value') IN ('bulk', 'list', 'junk'))
)
