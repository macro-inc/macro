WITH updated AS (
    UPDATE github_pull_request
    SET review_threads = CASE WHEN review_threads IS DISTINCT FROM $3::jsonb THEN $3::jsonb ELSE review_threads END,
        review_thread_comments = CASE WHEN review_thread_comments IS DISTINCT FROM $5::jsonb THEN $5::jsonb ELSE review_thread_comments END,
        review_threads_installation_id = CASE WHEN review_threads IS DISTINCT FROM $3::jsonb
            OR review_thread_comments IS DISTINCT FROM $5::jsonb
            OR review_threads_installation_id IS DISTINCT FROM $6 THEN $6 ELSE review_threads_installation_id END,
        review_threads_publish_pending = review_threads_publish_pending
            OR review_threads IS DISTINCT FROM $3::jsonb
            OR review_thread_comments IS DISTINCT FROM $5::jsonb
            OR review_threads_installation_id IS DISTINCT FROM $6,
        review_threads_observed_at = $4,
        updated_at = CASE WHEN review_threads IS DISTINCT FROM $3::jsonb
                              OR review_thread_comments IS DISTINCT FROM $5::jsonb
                              OR review_threads_installation_id IS DISTINCT FROM $6
                          THEN now() ELSE updated_at END
    WHERE repository_id = $1 AND number = $2
      AND (review_threads_observed_at IS NULL OR review_threads_observed_at <= $4)
    RETURNING github_key, review_threads_publish_pending
)
SELECT updated.github_key AS "github_key!", record.id
FROM updated
LEFT JOIN LATERAL (
    SELECT entity.id
    FROM (
        SELECT id, stored_for_id, stored_for_auth_entity
        FROM foreign_entity
        WHERE lower(foreign_entity_id) = lower(updated.github_key)
          AND foreign_entity_source = 'github_pull_request'
        OFFSET 0
    ) entity
    WHERE EXISTS (
        SELECT 1 FROM github_app_installation installation
        WHERE installation.id = $6::text
          AND installation.source_id = entity.stored_for_id
          AND installation.source_type = CASE entity.stored_for_auth_entity
              WHEN 'user' THEN 'user'::github_app_installation_source_type
              WHEN 'team' THEN 'team'::github_app_installation_source_type
          END
        OFFSET 0
    )
) AS record ON true
WHERE updated.review_threads_publish_pending
