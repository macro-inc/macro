-- One user's provider cost per UTC day: every row (`usd`) and the
-- `count_usage = TRUE` rows billing charges (`counted_usd`). The cost
-- expression and fallback prices are usage.sql's; change the two together.
-- Index: ai_usage_user_id_created_at_idx (user_id, created_at DESC), not the
-- partial ai_usage_counted_user_created_at_idx, since uncounted rows count too.
-- Once ai_usage carries agent_user_id, an agent's read becomes
-- `agent_user_id = $1` UNION ALL `user_id = $1 AND agent_user_id IS NULL`.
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
    WHERE user_id = $1 AND created_at >= $2 AND created_at < $3
) AS usage
GROUP BY 1
ORDER BY 1
