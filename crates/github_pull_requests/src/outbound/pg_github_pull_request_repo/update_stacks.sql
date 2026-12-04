WITH supplied AS (
    SELECT github_key, code_review_stack
    FROM jsonb_to_recordset($1::jsonb)
        AS updates(github_key text, code_review_stack jsonb)
), eligible AS MATERIALIZED (
    SELECT supplied.github_key, supplied.code_review_stack, stored.code_review_stack AS previous_stack
    FROM supplied
    JOIN LATERAL (
        SELECT repository_id, code_review_stack
        FROM github_pull_request
        WHERE github_key = supplied.github_key
        OFFSET 0
        FOR UPDATE
    ) AS stored ON stored.repository_id = $2
), changed AS (
    UPDATE github_pull_request AS pr
    SET code_review_stack = eligible.code_review_stack, updated_at = now()
    FROM eligible
    -- Use the stable key so a row version committed during the lock wait still updates.
    WHERE pr.github_key = eligible.github_key
      AND eligible.previous_stack IS DISTINCT FROM eligible.code_review_stack
    RETURNING pr.github_key
)
SELECT eligible.github_key AS "github_key!", record.id
FROM eligible
LEFT JOIN LATERAL (
    SELECT id
    FROM foreign_entity
    WHERE lower(foreign_entity_id) = lower(eligible.github_key)
      AND foreign_entity_source = 'github_pull_request'
    OFFSET 0
) AS record ON true
