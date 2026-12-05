WITH updated AS (
    UPDATE github_pull_request
    SET review_threads = $3::jsonb,
        review_thread_comments = $5::jsonb,
        review_threads_installation_id = $6,
        review_threads_fetched_at = $4,
        updated_at = now()
    WHERE repository_id = $1 AND number = $2
      AND (review_threads_fetched_at IS NULL OR review_threads_fetched_at <= $4)
      AND (review_threads IS DISTINCT FROM $3::jsonb
           OR review_thread_comments IS DISTINCT FROM $5::jsonb
           OR review_threads_installation_id IS DISTINCT FROM $6)
    RETURNING github_key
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
