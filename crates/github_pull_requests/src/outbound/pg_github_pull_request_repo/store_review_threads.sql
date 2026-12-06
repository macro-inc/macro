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
),
pull_request_records AS MATERIALIZED (
    SELECT updated.github_key, entity.id, entity.stored_for_id, entity.stored_for_auth_entity
    FROM updated
    JOIN foreign_entity entity
      ON lower(entity.foreign_entity_id) = lower(updated.github_key)
     AND entity.foreign_entity_source = 'github_pull_request'
),
-- Only the fetching installation's current source records can receive realtime updates.
installation_records AS (
    SELECT entity.github_key, entity.id
    FROM pull_request_records entity
    WHERE EXISTS (
        SELECT 1 FROM github_app_installation installation
        WHERE installation.id = $6::text
          AND installation.source_id = entity.stored_for_id
          AND installation.source_type = CASE entity.stored_for_auth_entity
              WHEN 'user' THEN 'user'::github_app_installation_source_type
              WHEN 'team' THEN 'team'::github_app_installation_source_type
          END
    )
)
SELECT updated.github_key AS "github_key!", installation_records.id
FROM updated
LEFT JOIN installation_records USING (github_key)
