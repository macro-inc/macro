-- What each of an owner's routines spent since a time, the routines each
-- created included (the routines list). Stamped rows, sub-routines and runs
-- are read as in routine_usage.sql, per routine and newest first, up to a
-- budget each: the routine and its sub-routines still to run share its run
-- budget evenly. Rows in its runs' sessions are read up to the call budget
-- per routine, and the unstamped ones are its Ask AI turns. A routine that
-- ran out of a budget, or has more sub-routines than one read covers, is
-- marked partial: its totals are a lower bound. A routine with nothing read is left out unless it is
-- partial.
-- $1 owner, $2 routine ids, $3 since, $4..$7 fallback token prices,
-- $8 stamped call budget, $9 run budget, $10 finished one-time
-- sub-routines read, each per routine, $11 most sub-routines still to run,
-- $12 runs read per finished one-time sub-routine.
WITH asked AS MATERIALIZED (
    -- Each asked id by primary key, then its owner checked; OFFSET 0 keeps
    -- the planner from walking every routine of the owner to find them.
    SELECT a.id
    FROM (SELECT DISTINCT unnest($2::uuid[]) AS id) AS ids
    CROSS JOIN LATERAL (
        SELECT a.id, a.owner
        FROM scheduled_action AS a
        WHERE a.id = ids.id
        OFFSET 0
    ) AS a
    WHERE a.owner = $1
), children AS MATERIALIZED (
    SELECT asked.id AS routine_id, c.id, c.finished
    FROM asked
    CROSS JOIN LATERAL (
        (
            SELECT child.id, FALSE AS finished
            FROM scheduled_action AS child
            WHERE child.parent_id = asked.id AND child.parent_id IS NOT NULL
              AND NOT (child.trigger_type = 'once' AND child.next_run_at IS NULL)
            LIMIT $11::bigint + 1
        )
        UNION ALL
        (
            SELECT child.id, TRUE
            FROM scheduled_action AS child
            WHERE child.parent_id = asked.id
              AND child.trigger_type = 'once' AND child.next_run_at IS NULL
            ORDER BY child.created_by_run_id DESC
            LIMIT $10 + 1
        )
    ) AS c
), counts AS MATERIALIZED (
    SELECT routine_id,
           COUNT(*) FILTER (WHERE NOT finished) AS active,
           COUNT(*) FILTER (WHERE finished) AS finished
    FROM children
    GROUP BY routine_id
), members AS MATERIALIZED (
    -- A share is the run budget over the routine and its sub-routines still
    -- to run, rounded up.
    SELECT m.routine_id, m.id, m.finished,
           CASE
               WHEN m.finished THEN $12::int
               ELSE (($9::int + COALESCE(counts.active, 0))
                   / (1 + COALESCE(counts.active, 0)))::int
           END AS share
    FROM (
        SELECT asked.id AS routine_id, asked.id, FALSE AS finished
        FROM asked
        UNION ALL
        SELECT children.routine_id, children.id, children.finished
        FROM children
    ) AS m
    LEFT JOIN counts ON counts.routine_id = m.routine_id
), stamped AS MATERIALIZED (
    SELECT asked.id AS routine_id, s.*
    FROM asked
    CROSS JOIN LATERAL (
        SELECT s.*
        FROM (
            (
                SELECT u.created_at, u.count_usage, u.agent_api_key_id, u.total,
                       u.input_tokens, u.output_tokens,
                       u.cache_read_input_tokens, u.cache_write_input_tokens
                FROM ai_usage AS u
                WHERE u.routine_root_id = asked.id AND u.created_at >= $3
                ORDER BY u.created_at DESC
                LIMIT $8 + 1
            )
            UNION ALL
            (
                SELECT u.created_at, u.count_usage, u.agent_api_key_id, u.total,
                       u.input_tokens, u.output_tokens,
                       u.cache_read_input_tokens, u.cache_write_input_tokens
                FROM ai_usage AS u
                WHERE u.routine_id = asked.id AND u.routine_root_id <> u.routine_id
                  AND u.created_at >= $3
                ORDER BY u.created_at DESC
                LIMIT $8 + 1
            )
        ) AS s
        ORDER BY s.created_at DESC
        LIMIT $8 + 1
    ) AS s
), runs AS MATERIALIZED (
    SELECT m.routine_id, m.id AS member, m.share, r.id, r.end_time
    FROM members AS m
    CROSS JOIN LATERAL (
        SELECT r.id, r.end_time
        FROM action_execution_record AS r
        WHERE r.action_id = m.id AND r.start_time >= $3 - interval '1 hour'
        ORDER BY r.start_time DESC
        LIMIT m.share + 1
    ) AS r
), run_lists AS MATERIALIZED (
    -- Each routine's runs, gathered in one pass over the runs read.
    SELECT routine_id, array_agg(id) AS ids, array_agg(end_time) AS ends
    FROM runs
    GROUP BY routine_id
), turns AS MATERIALIZED (
    SELECT run_lists.routine_id, turn.*
    FROM run_lists
    CROSS JOIN LATERAL (
        -- One range of the session index per run, its rows up to 30 seconds
        -- after it ended, stopping at the call budget (any overflow makes
        -- the routine partial, so the order runs are read in doesn't
        -- matter). Stamped rows count toward the budget, so a session full
        -- of them can't make the read unbounded. The bounds are written on
        -- (session, time) so only the session index can serve them, whatever
        -- the statistics.
        SELECT turn.*
        FROM unnest(run_lists.ids, run_lists.ends) AS r(id, end_time)
        CROSS JOIN LATERAL (
            SELECT u.routine_root_id IS NULL AS unstamped,
                   u.count_usage, u.agent_api_key_id IS NOT NULL AS own_key,
                   u.total IS NULL AS unpriced,
                   COALESCE(u.total::float8,
                       u.input_tokens::float8 / 1000000.0 * $4
                       + u.output_tokens::float8 / 1000000.0 * $5
                       + u.cache_read_input_tokens::float8 / 1000000.0 * $6
                       + u.cache_write_input_tokens::float8 / 1000000.0 * $7) AS usd,
                   u.input_tokens, u.output_tokens,
                   u.cache_read_input_tokens, u.cache_write_input_tokens
            FROM ai_usage AS u
            WHERE u.agent_session_id = r.id
              AND (u.agent_session_id, u.created_at) >= (r.id, $3)
              AND (u.agent_session_id, u.created_at)
                  <= (r.id, r.end_time + interval '30 seconds')
            ORDER BY u.created_at DESC
            LIMIT $8 + 1
        ) AS turn
        LIMIT $8 + 1
    ) AS turn
), calls AS (
    SELECT routine_id, FALSE AS turn, count_usage,
           agent_api_key_id IS NOT NULL AS own_key, total IS NULL AS unpriced,
           COALESCE(total::float8,
               input_tokens::float8 / 1000000.0 * $4
               + output_tokens::float8 / 1000000.0 * $5
               + cache_read_input_tokens::float8 / 1000000.0 * $6
               + cache_write_input_tokens::float8 / 1000000.0 * $7) AS usd,
           input_tokens, output_tokens, cache_read_input_tokens, cache_write_input_tokens
    FROM stamped
    UNION ALL
    SELECT routine_id, TRUE, count_usage, own_key, unpriced, usd,
           input_tokens, output_tokens, cache_read_input_tokens, cache_write_input_tokens
    FROM turns
    WHERE unstamped
), sums AS (
    SELECT routine_id,
           COUNT(*) FILTER (WHERE NOT turn) AS stamped_calls,
           COUNT(*) AS calls, SUM(usd) AS usd,
           SUM(usd) FILTER (WHERE count_usage) AS counted_usd,
           SUM(usd) FILTER (WHERE own_key) AS own_key_usd,
           COUNT(*) FILTER (WHERE unpriced) AS unpriced_calls,
           SUM(input_tokens) AS input_tokens, SUM(output_tokens) AS output_tokens,
           SUM(cache_read_input_tokens) AS cache_read_tokens,
           SUM(cache_write_input_tokens) AS cache_write_tokens
    FROM calls
    GROUP BY routine_id
), ran_out AS (
    SELECT DISTINCT routine_id
    FROM (
        SELECT routine_id
        FROM runs
        GROUP BY routine_id, member, share
        HAVING COUNT(*) > share
        UNION ALL
        SELECT routine_id
        FROM counts
        WHERE active > $11::bigint OR finished > $10
        UNION ALL
        SELECT routine_id
        FROM turns
        GROUP BY routine_id
        HAVING COUNT(*) > $8
    ) AS over
)
SELECT asked.id AS "routine_id!",
       (COALESCE(sums.stamped_calls, 0) > $8
        OR ran_out.routine_id IS NOT NULL) AS "partial!",
       COALESCE(sums.calls, 0) AS "calls!",
       ROUND(COALESCE(sums.usd, 0) * 1000000)::bigint AS "cost_micros!",
       ROUND(COALESCE(sums.counted_usd, 0) * 1000000)::bigint AS "counted_cost_micros!",
       ROUND(COALESCE(sums.own_key_usd, 0) * 1000000)::bigint AS "own_key_cost_micros!",
       COALESCE(sums.unpriced_calls, 0) AS "unpriced_calls!",
       COALESCE(sums.input_tokens, 0)::bigint AS "input_tokens!",
       COALESCE(sums.output_tokens, 0)::bigint AS "output_tokens!",
       COALESCE(sums.cache_read_tokens, 0)::bigint AS "cache_read_tokens!",
       COALESCE(sums.cache_write_tokens, 0)::bigint AS "cache_write_tokens!"
FROM asked
LEFT JOIN sums ON sums.routine_id = asked.id
LEFT JOIN ran_out ON ran_out.routine_id = asked.id
WHERE sums.routine_id IS NOT NULL OR ran_out.routine_id IS NOT NULL
