WITH requested AS MATERIALIZED (
    SELECT entity_type, current_id, array_agg(source_id) AS source_ids
    FROM UNNEST($1::text[], $2::text[], $3::text[]) AS k(entity_type, source_id, current_id)
    GROUP BY entity_type, current_id
)
SELECT k.current_id AS "current_id!",
       a.id AS "id!", a.agent_correlation_id, a.agent_verb,
       a.actor_id AS "actor_id!", a.action AS "action!", a.action_payload,
       a.subject_id AS "subject_id!", a.entity_type AS "entity_type!",
       a.entity_id AS "entity_id!", a.occurred_at AS "occurred_at!"
FROM requested k
JOIN LATERAL (
    SELECT page.*
    FROM UNNEST(k.source_ids) AS source(entity_id)
    JOIN LATERAL (
        SELECT e.id, e.agent_correlation_id, e.agent_verb, e.actor_id,
               e.action, e.action_payload, e.subject_id, e.entity_type,
               e.entity_id, e.occurred_at
        FROM activity_events e
        WHERE e.entity_type = k.entity_type AND e.entity_id = source.entity_id
        ORDER BY e.occurred_at DESC, e.id DESC
        LIMIT $4
    ) page ON TRUE
    ORDER BY page.occurred_at DESC, page.id DESC
    LIMIT $4
) a ON TRUE
ORDER BY a.occurred_at DESC, a.id DESC
