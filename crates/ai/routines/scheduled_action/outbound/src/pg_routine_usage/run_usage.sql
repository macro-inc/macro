-- What each of a page of a routine's runs spent, by source, feature, model
-- and step. Stamped rows are found by run; Ask AI turns, which carry no
-- routine, by the run's session (its id), in time order, with turns more
-- than 30 seconds after the run ended marked as follow-up chat. Each path
-- reads at most a budget of rows per run, so a run whose groups on one path
-- add up to more than the budget was read in part; the session is read
-- oldest first, so what is cut is follow-up chat before the run's own
-- turns.
-- $1 routine, $2 run ids (at most a page), $3..$6 fallback token prices,
-- $7 call budget per run and path.
WITH runs AS MATERIALIZED (
    -- Read the asked runs by id, then keep the routine's: OFFSET 0 keeps the
    -- planner from walking every run of the routine to find them.
    SELECT r.id, r.end_time
    FROM (
        SELECT a.id, a.action_id, a.end_time
        FROM action_execution_record AS a
        WHERE a.id = ANY($2::uuid[])
        OFFSET 0
    ) AS r
    WHERE r.action_id = $1
), calls AS (
    SELECT runs.id AS run_id, call.source, call.feature, call.model, call.step,
           call.source = 'ask_ai'
               AND call.created_at > runs.end_time + interval '30 seconds' AS follow_up,
           call.count_usage, call.own_key, call.unpriced, call.usd,
           call.input_tokens, call.output_tokens,
           call.cache_read_input_tokens, call.cache_write_input_tokens
    FROM runs
    -- One probe of each index per run; each LIMIT keeps the planner from
    -- walking the session index across every session instead, and the
    -- session's ORDER BY makes that probe a walk of the session's range of
    -- the index that stops at the budget.
    CROSS JOIN LATERAL (
        (
            SELECT CASE
                       WHEN u.feature IN ('routine_condition', 'automation') THEN 'condition'
                       WHEN u.feature = 'routine_code_upgrade' THEN 'sdk_upgrade'
                       ELSE 'code'
                   END AS source,
                   u.feature, u.model, u.routine_step AS step, u.created_at, u.count_usage,
                   u.agent_api_key_id IS NOT NULL AS own_key, u.total IS NULL AS unpriced,
                   COALESCE(u.total::float8,
                       u.input_tokens::float8 / 1000000.0 * $3
                       + u.output_tokens::float8 / 1000000.0 * $4
                       + u.cache_read_input_tokens::float8 / 1000000.0 * $5
                       + u.cache_write_input_tokens::float8 / 1000000.0 * $6) AS usd,
                   u.input_tokens, u.output_tokens,
                   u.cache_read_input_tokens, u.cache_write_input_tokens
            FROM ai_usage AS u
            WHERE u.routine_run_id = runs.id
            LIMIT $7 + 1
        )
        UNION ALL
        (
            SELECT 'ask_ai', u.feature, u.model, NULL::smallint, u.created_at, u.count_usage,
                   u.agent_api_key_id IS NOT NULL, u.total IS NULL,
                   COALESCE(u.total::float8,
                       u.input_tokens::float8 / 1000000.0 * $3
                       + u.output_tokens::float8 / 1000000.0 * $4
                       + u.cache_read_input_tokens::float8 / 1000000.0 * $5
                       + u.cache_write_input_tokens::float8 / 1000000.0 * $6),
                   u.input_tokens, u.output_tokens,
                   u.cache_read_input_tokens, u.cache_write_input_tokens
            FROM ai_usage AS u
            WHERE u.agent_session_id = runs.id AND u.routine_root_id IS NULL
            ORDER BY u.created_at
            LIMIT $7 + 1
        )
    ) AS call
)
SELECT run_id AS "run_id!", source AS "source!", feature AS "feature!", model AS "model!",
       step, follow_up AS "follow_up!",
       COUNT(*) AS "calls!",
       ROUND(COALESCE(SUM(usd), 0) * 1000000)::bigint AS "cost_micros!",
       ROUND(COALESCE(SUM(usd) FILTER (WHERE count_usage), 0) * 1000000)::bigint
           AS "counted_cost_micros!",
       ROUND(COALESCE(SUM(usd) FILTER (WHERE own_key), 0) * 1000000)::bigint
           AS "own_key_cost_micros!",
       COUNT(*) FILTER (WHERE unpriced) AS "unpriced_calls!",
       COALESCE(SUM(input_tokens), 0)::bigint AS "input_tokens!",
       COALESCE(SUM(output_tokens), 0)::bigint AS "output_tokens!",
       COALESCE(SUM(cache_read_input_tokens), 0)::bigint AS "cache_read_tokens!",
       COALESCE(SUM(cache_write_input_tokens), 0)::bigint AS "cache_write_tokens!"
FROM calls
GROUP BY run_id, source, feature, model, step, follow_up
