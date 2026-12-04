WITH updated AS (
    UPDATE github_pull_request
    SET review_threads = $3::jsonb,
        review_thread_comments = $5::jsonb,
        review_threads_observed_at = $4,
        updated_at = CASE WHEN review_threads IS DISTINCT FROM $3::jsonb
                              OR review_thread_comments IS DISTINCT FROM $5::jsonb
                          THEN now() ELSE updated_at END
    WHERE repository_id = $1 AND number = $2
      AND (review_threads_observed_at IS NULL OR review_threads_observed_at <= $4)
    RETURNING github_key
)
SELECT updated.github_key AS "github_key!", record.id
FROM updated
LEFT JOIN LATERAL (
    SELECT id
    FROM foreign_entity
    WHERE lower(foreign_entity_id) = lower(updated.github_key)
      AND foreign_entity_source = 'github_pull_request'
    OFFSET 0
) AS record ON true
