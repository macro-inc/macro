WITH visible_source AS MATERIALIZED (
    SELECT 1
    WHERE ($4::text = 'user' AND $2::text = $5::text)
       OR ($4::text = 'team' AND EXISTS (
           SELECT 1 FROM team_user WHERE team_id = $3::uuid AND user_id = $5::text
       ))
)
SELECT requested.github_key AS "github_key!", record.id AS "id!"
FROM unnest($1::text[]) requested(github_key)
CROSS JOIN LATERAL (
    SELECT id FROM foreign_entity
    WHERE ARRAY[stored_for_id, stored_for_auth_entity, lower(foreign_entity_id)]
              = ARRAY[$2::text, $4::text, lower(requested.github_key)]
      AND foreign_entity_source = 'github_pull_request'
      AND EXISTS (SELECT 1 FROM visible_source)
    ORDER BY id
    LIMIT 1
) record
LIMIT 1000
