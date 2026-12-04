-- One agent teammate's provider cost per UTC day: every row (`usd`) and the
-- `count_usage = TRUE` rows billing charges (`counted_usd`). The cost
-- expression and fallback prices are usage.sql's; change the two together.
-- An agent's calls are billed to its creator and keep the agent in
-- `agent_user_id` (index ai_usage_agent_user_id_created_at_idx, partial on
-- agent_user_id IS NOT NULL, which `= $1` implies). Calls from before that
-- column were recorded as the agent's own (`user_id = $1`, `agent_user_id`
-- NULL; index ai_usage_user_id_created_at_idx). UNION ALL keeps each branch
-- on its index, where an OR would scan; the branches share no row.
SELECT (usage.created_at AT TIME ZONE 'UTC')::date AS "day!",
       COALESCE(SUM(usage.usd), 0)::float8 AS "usd!",
       COALESCE(SUM(usage.usd) FILTER (WHERE usage.count_usage), 0)::float8 AS "counted_usd!"
FROM (
    SELECT created_at, count_usage,
           COALESCE(
               total::float8,
               input_tokens::float8 / 1000000.0 * $4
                   + output_tokens::float8 / 1000000.0 * $5
                   + cache_read_input_tokens::float8 / 1000000.0 * $6
                   + cache_write_input_tokens::float8 / 1000000.0 * $7
           ) AS usd
    FROM ai_usage
    WHERE agent_user_id = $1 AND created_at >= $2 AND created_at < $3
    UNION ALL
    SELECT created_at, count_usage,
           COALESCE(
               total::float8,
               input_tokens::float8 / 1000000.0 * $4
                   + output_tokens::float8 / 1000000.0 * $5
                   + cache_read_input_tokens::float8 / 1000000.0 * $6
                   + cache_write_input_tokens::float8 / 1000000.0 * $7
           ) AS usd
    FROM ai_usage
    WHERE user_id = $1 AND agent_user_id IS NULL
      AND created_at >= $2 AND created_at < $3
) AS usage
GROUP BY 1
ORDER BY 1
