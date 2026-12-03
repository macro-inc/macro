WITH supplied AS (
    SELECT github_key, code_review_stack
    FROM jsonb_to_recordset($1::jsonb)
        AS updates(github_key text, code_review_stack jsonb)
), changed AS (
    UPDATE github_pull_request AS pr
    SET code_review_stack = supplied.code_review_stack, updated_at = now()
    FROM supplied
    WHERE pr.github_key = supplied.github_key
      AND pr.code_review_stack IS DISTINCT FROM supplied.code_review_stack
    RETURNING pr.github_key
)
SELECT supplied.github_key AS "github_key!", record.id
FROM supplied
JOIN github_pull_request AS stored ON stored.github_key = supplied.github_key
LEFT JOIN foreign_entity AS record
    ON record.foreign_entity_id = supplied.github_key
   AND record.foreign_entity_source = 'github_pull_request'
