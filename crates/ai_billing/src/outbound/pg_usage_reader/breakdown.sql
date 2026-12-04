-- One user's counted AI usage in a period by category, with each category's
-- largest sources: the routines, agent teammates or agent sessions behind it.
--
-- `usage` reads only the user's counted rows in the period, through the
-- partial index ai_usage_counted_user_created_at_idx (user_id, created_at
-- DESC) WHERE count_usage = TRUE. The cost expression and fallback prices are
-- usage.sql's; change the two together.
--
-- A row's agent session is its `agent_session_id`, or, for a Claude or Codex
-- harness call (feature agent_session, which the Anthropic gateway records
-- with the session as its entity), its `entity`. `usage` sums the rows per
-- session first, so each session is then looked up by primary key once per
-- feature, with the source that opened it: a routine (`routine_id`), or an
-- agent a routine started (`root_routine_id`). The lookup is a LATERAL
-- subquery with a LIMIT, which keeps the planner from pulling it up into a
-- join: pulled up, it read every agent session to hash-join them, and a join
-- of two CTEs became a nested loop over every pair. A deleted session's
-- source is deleted with it, so its usage falls back to Chats & agents.
--
-- Categories, first match wins: agent_teammates (the call was an agent
-- teammate's, billed to its creator), routines (a routine's session, or an
-- `automation` call, whose entity is the routine), chats_and_agents (any
-- other session, and session features recorded without one), documents,
-- sdk_and_api, other. Keep the list in step with `UsageCategory`.
WITH usage AS (
    SELECT feature, agent_user_id,
           CASE WHEN feature = 'automation' THEN entity END AS automation_routine_id,
           COALESCE(
               agent_session_id,
               CASE WHEN feature = 'agent_session' THEN entity END
           ) AS session_id,
           SUM(COALESCE(
               total::float8,
               input_tokens::float8 / 1000000.0 * $4
                   + output_tokens::float8 / 1000000.0 * $5
                   + cache_read_input_tokens::float8 / 1000000.0 * $6
                   + cache_write_input_tokens::float8 / 1000000.0 * $7
           )) AS usd
    FROM ai_usage
    WHERE user_id = $1 AND created_at >= $2 AND created_at < $3
      AND count_usage = TRUE
    GROUP BY 1, 2, 3, 4
), classified AS (
    SELECT usage.usd,
           CASE
               WHEN usage.agent_user_id IS NOT NULL THEN 'agent_teammates'
               WHEN session.routine_id IS NOT NULL OR usage.feature = 'automation'
                   THEN 'routines'
               WHEN session.id IS NOT NULL
                   OR usage.feature IN (
                       'chat', 'agent_session', 'agent_repository_choice',
                       'web_search', 'image_generation'
                   )
                   THEN 'chats_and_agents'
               WHEN usage.feature = 'ai_editing' THEN 'documents'
               WHEN usage.feature = 'dynamic_completions_api' THEN 'sdk_and_api'
               ELSE 'other'
           END AS category,
           CASE
               WHEN usage.agent_user_id IS NOT NULL THEN usage.agent_user_id
               WHEN session.routine_id IS NOT NULL THEN session.routine_id::text
               WHEN usage.feature = 'automation' THEN usage.automation_routine_id::text
               ELSE session.id::text
           END AS source
    FROM usage
    LEFT JOIN LATERAL (
        SELECT session.id,
               COALESCE(source.routine_id, source.root_routine_id) AS routine_id
        FROM agent_session AS session
        LEFT JOIN agent_session_source AS source ON source.id = session.source_id
        WHERE session.id = usage.session_id
        LIMIT 1
    ) AS session ON TRUE
), sources AS (
    SELECT category, source, SUM(usd) AS usd
    FROM classified
    GROUP BY category, source
), ranked AS (
    SELECT category, source, usd,
           ROW_NUMBER() OVER (PARTITION BY category ORDER BY usd DESC, source) AS rank
    FROM sources
    WHERE source IS NOT NULL
)
-- A category's total (source NULL), then its largest sources.
SELECT category AS "category!", NULL::text AS "source?", SUM(usd)::float8 AS "usd!"
FROM sources
GROUP BY category
UNION ALL
SELECT category, source, usd::float8
FROM ranked
WHERE rank <= $8
