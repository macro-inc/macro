-- One user's counted provider cost per UTC day. The cost expression and the
-- `count_usage = TRUE` filter are usage.sql's, with the same fallback prices;
-- change the two together. Index: ai_usage_user_id_created_at_idx.
-- Agent model usage is moving to rows owned by the agent's owner with
-- ai_usage.agent_user_id naming the agent (read by
-- PgUsageReader::usage_cost_cents_by_agent); an agent's costs switch to that
-- read when it lands.
SELECT (usage.created_at AT TIME ZONE 'UTC')::date AS "day!",
       SUM(COALESCE(
           usage.total::float8,
           usage.input_tokens::float8 / 1000000.0 * $4
               + usage.output_tokens::float8 / 1000000.0 * $5
               + usage.cache_read_input_tokens::float8 / 1000000.0 * $6
               + usage.cache_write_input_tokens::float8 / 1000000.0 * $7
       ))::float8 AS "usd!"
FROM ai_usage AS usage
WHERE usage.user_id = $1 AND usage.created_at >= $2 AND usage.created_at < $3
  AND usage.count_usage = TRUE
GROUP BY 1
ORDER BY 1
