-- A routine's usage in a window, the routines it created included: by
-- routine and step, by model, by day, and its heaviest runs.
--
-- Stamped rows come from two indexes: by root, the routine's own rows and
-- its sub-routines'; by routine, a sub-routine's own rows. Ask AI turns
-- carry no routine, so they are found through the runs that started them (a
-- run's id is its session's): the session's rows from the window's start
-- to 30 seconds after the run ended, a range of the session index, so
-- follow-up chat is never read. A run lasts at most 20 minutes, so runs
-- that started an hour before a point cover every turn after it.
--
-- Runs are read for the routine, its sub-routines still to run and its
-- newest finished one-time ones. The routine and the sub-routines still to
-- run share the run budget evenly, each reading its newest runs up to its
-- share. A finished one-time sub-routine ran once, so each reads a few.
--
-- Each path reads at most a budget of rows, newest first. When the stamped
-- calls or a share run out, the window is shortened to start where what
-- was read is complete: the local midnight after the oldest call read, or
-- after an hour past the oldest run read, or that point itself when the
-- midnight is past the window's end. Ask AI turns are then read from that
-- start, newest run first, up to the call budget in all (every row of their
-- sessions counts, stamped or not); when they run out,
-- the start moves the same way to an hour past the start of the run being
-- read. A start is never past the window's end. Every row carries the
-- start used; a 'window' row carries it when nothing was spent. A family with more
-- sub-routines than one read covers (more still to run than the cap on
-- creating them, which an edit can exceed; more finished one-time ones than
-- the budget; or one of those with more runs than it reads) is marked
-- partial on every row instead: no start makes it complete.
-- $1 routine, $2..$3 window, $4 time zone, $5..$8 fallback token prices,
-- $9 most runs listed, $10 stamped call budget, $11 run budget,
-- $12 finished one-time sub-routines read, $13 most sub-routines still to
-- run, $14 runs read per finished one-time sub-routine.
WITH children AS MATERIALIZED (
    (
        SELECT a.id, FALSE AS finished
        FROM scheduled_action AS a
        WHERE a.parent_id = $1 AND a.parent_id IS NOT NULL
          AND NOT (a.trigger_type = 'once' AND a.next_run_at IS NULL)
        LIMIT $13::bigint + 1
    )
    UNION ALL
    (
        SELECT a.id, TRUE
        FROM scheduled_action AS a
        WHERE a.parent_id = $1 AND a.trigger_type = 'once' AND a.next_run_at IS NULL
        ORDER BY a.created_by_run_id DESC
        LIMIT $12 + 1
    )
), members AS MATERIALIZED (
    -- A share is the run budget over the routine and its sub-routines still
    -- to run, rounded up.
    SELECT m.id, m.finished,
           CASE
               WHEN m.finished THEN $14::int
               ELSE (($11::int + active.n) / (1 + active.n))::int
           END AS share
    FROM (
        SELECT $1::uuid AS id, FALSE AS finished
        UNION ALL
        SELECT children.id, children.finished FROM children
    ) AS m
    CROSS JOIN (SELECT COUNT(*) AS n FROM children WHERE NOT finished) AS active
), stamped AS MATERIALIZED (
    SELECT s.*
    FROM (
        (
            SELECT u.routine_id, u.routine_run_id, u.feature, u.model, u.routine_step,
                   u.created_at, u.count_usage, u.agent_api_key_id, u.total,
                   u.input_tokens, u.output_tokens,
                   u.cache_read_input_tokens, u.cache_write_input_tokens
            FROM ai_usage AS u
            WHERE u.routine_root_id = $1 AND u.created_at >= $2 AND u.created_at < $3
            ORDER BY u.created_at DESC
            LIMIT $10 + 1
        )
        UNION ALL
        (
            SELECT u.routine_id, u.routine_run_id, u.feature, u.model, u.routine_step,
                   u.created_at, u.count_usage, u.agent_api_key_id, u.total,
                   u.input_tokens, u.output_tokens,
                   u.cache_read_input_tokens, u.cache_write_input_tokens
            FROM ai_usage AS u
            WHERE u.routine_id = $1 AND u.routine_root_id <> u.routine_id
              AND u.created_at >= $2 AND u.created_at < $3
            ORDER BY u.created_at DESC
            LIMIT $10 + 1
        )
    ) AS s
    ORDER BY s.created_at DESC
    LIMIT $10 + 1
), runs AS MATERIALIZED (
    SELECT m.id AS member, m.finished, m.share, r.id, r.action_id, r.start_time, r.end_time
    FROM members AS m
    CROSS JOIN LATERAL (
        SELECT r.id, r.action_id, r.start_time, r.end_time
        FROM action_execution_record AS r
        WHERE r.action_id = m.id
          AND r.start_time >= $2 - interval '1 hour' AND r.start_time < $3
        ORDER BY r.start_time DESC
        LIMIT m.share + 1
    ) AS r
), ran_out AS MATERIALIZED (
    SELECT member, finished, MIN(start_time) AS oldest
    FROM runs
    GROUP BY member, finished, share
    HAVING COUNT(*) > share
), partial AS MATERIALIZED (
    SELECT (SELECT COUNT(*) FROM children WHERE NOT finished) > $13::bigint
        OR (SELECT COUNT(*) FROM children WHERE finished) > $12
        OR EXISTS (SELECT 1 FROM ran_out WHERE finished) AS partial
), start0 AS MATERIALIZED (
    SELECT GREATEST(
               $2::timestamptz,
               MAX(CASE WHEN midnight < $3 THEN midnight ELSE complete END)
           ) AS at
    FROM (
        SELECT complete,
               (date_trunc('day', (complete AT TIME ZONE $4) - interval '1 microsecond')
                + interval '1 day') AT TIME ZONE $4 AS midnight
        FROM (
            SELECT MIN(created_at) + interval '1 microsecond' AS complete
            FROM stamped
            HAVING COUNT(*) > $10
            UNION ALL
            SELECT oldest + interval '1 hour'
            FROM ran_out
            WHERE NOT finished
        ) AS cut
    ) AS cuts
), turns AS MATERIALIZED (
    -- One range of the session index per run, newest run first, its rows
    -- up to 30 seconds after it ended, stopping at the call budget. Every
    -- row read counts toward it, stamped or not, so a session full of
    -- another routine's stamped rows can't make the read unbounded; only
    -- the unstamped ones are its Ask AI turns. The bounds are written on
    -- (session, time) so only the session index can serve them, whatever
    -- the statistics; OFFSET 0 keeps the planner from walking that index
    -- across every session.
    SELECT r.action_id, r.id AS run_id, r.start_time, turn.*
    FROM (
        SELECT r.action_id, r.id, r.start_time, r.end_time
        FROM runs AS r
        CROSS JOIN start0
        WHERE r.start_time >= start0.at - interval '1 hour'
        ORDER BY r.start_time DESC, r.id
    ) AS r
    CROSS JOIN start0
    CROSS JOIN LATERAL (
        SELECT u.routine_root_id IS NULL AS unstamped,
               u.feature, u.model, u.created_at, u.count_usage,
               u.agent_api_key_id IS NOT NULL AS own_key, u.total IS NULL AS unpriced,
               COALESCE(u.total::float8,
                   u.input_tokens::float8 / 1000000.0 * $5
                   + u.output_tokens::float8 / 1000000.0 * $6
                   + u.cache_read_input_tokens::float8 / 1000000.0 * $7
                   + u.cache_write_input_tokens::float8 / 1000000.0 * $8) AS usd,
               u.input_tokens, u.output_tokens,
               u.cache_read_input_tokens, u.cache_write_input_tokens
        FROM ai_usage AS u
        WHERE u.agent_session_id = r.id
          AND (u.agent_session_id, u.created_at) >= (r.id, start0.at)
          AND (u.agent_session_id, u.created_at) < (r.id, $3)
          AND (u.agent_session_id, u.created_at)
              <= (r.id, r.end_time + interval '30 seconds')
        ORDER BY u.created_at DESC
        LIMIT $10 + 1
        OFFSET 0
    ) AS turn
    ORDER BY r.start_time DESC, r.id
    LIMIT $10 + 1
), start AS MATERIALIZED (
    SELECT LEAST(
               $3::timestamptz,
               GREATEST(
                   start0.at,
                   MAX(CASE WHEN cut.midnight < $3 THEN cut.midnight ELSE cut.complete END)
               )
           ) AS at
    FROM start0
    LEFT JOIN (
        SELECT complete,
               (date_trunc('day', (complete AT TIME ZONE $4) - interval '1 microsecond')
                + interval '1 day') AT TIME ZONE $4 AS midnight
        FROM (
            SELECT MIN(start_time) + interval '1 hour' AS complete
            FROM turns
            HAVING COUNT(*) > $10
        ) AS ran_out
    ) AS cut ON TRUE
    GROUP BY start0.at
), calls AS MATERIALIZED (
    SELECT s.routine_id, s.routine_run_id AS run_id,
           CASE
               WHEN s.feature IN ('routine_condition', 'automation') THEN 'condition'
               WHEN s.feature = 'routine_code_upgrade' THEN 'sdk_upgrade'
               ELSE 'code'
           END AS source,
           s.feature, s.model, s.routine_step AS step, s.created_at, s.count_usage,
           s.agent_api_key_id IS NOT NULL AS own_key, s.total IS NULL AS unpriced,
           COALESCE(s.total::float8,
               s.input_tokens::float8 / 1000000.0 * $5
               + s.output_tokens::float8 / 1000000.0 * $6
               + s.cache_read_input_tokens::float8 / 1000000.0 * $7
               + s.cache_write_input_tokens::float8 / 1000000.0 * $8) AS usd,
           s.input_tokens, s.output_tokens,
           s.cache_read_input_tokens, s.cache_write_input_tokens
    FROM stamped AS s
    CROSS JOIN start
    WHERE s.created_at >= start.at
    UNION ALL
    SELECT t.action_id, t.run_id, 'ask_ai', t.feature, t.model, NULL::smallint,
           t.created_at, t.count_usage, t.own_key, t.unpriced, t.usd,
           t.input_tokens, t.output_tokens,
           t.cache_read_input_tokens, t.cache_write_input_tokens
    FROM turns AS t
    CROSS JOIN start
    WHERE t.unstamped AND t.created_at >= start.at
), grouped AS (
    SELECT CASE
               WHEN GROUPING(routine_id, source, step) = 0 THEN 'step'
               WHEN GROUPING(routine_id) = 0 THEN 'routine'
               WHEN GROUPING(model, feature) = 0 THEN 'model'
               ELSE 'day'
           END AS kind,
           routine_id, routine_id = $1 AS direct, NULL::uuid AS run_id, source, step,
           model, feature, (created_at AT TIME ZONE $4)::date AS day,
           COUNT(DISTINCT run_id) AS runs, COUNT(*) AS calls,
           SUM(usd) AS usd,
           SUM(usd) FILTER (WHERE count_usage) AS counted_usd,
           SUM(usd) FILTER (WHERE own_key) AS own_key_usd,
           COUNT(*) FILTER (WHERE unpriced) AS unpriced_calls,
           SUM(input_tokens) AS input_tokens, SUM(output_tokens) AS output_tokens,
           SUM(cache_read_input_tokens) AS cache_read_tokens,
           SUM(cache_write_input_tokens) AS cache_write_tokens
    FROM calls
    GROUP BY GROUPING SETS (
        (routine_id, source, step),
        (routine_id),
        (model, feature),
        ((created_at AT TIME ZONE $4)::date, routine_id = $1, source)
    )
), heaviest AS (
    SELECT 'run' AS kind, routine_id, TRUE AS direct, run_id, NULL::text AS source,
           NULL::smallint AS step, NULL::text AS model, NULL::text AS feature,
           NULL::date AS day, 1::bigint AS runs, COUNT(*) AS calls,
           SUM(usd) AS usd,
           SUM(usd) FILTER (WHERE count_usage) AS counted_usd,
           SUM(usd) FILTER (WHERE own_key) AS own_key_usd,
           COUNT(*) FILTER (WHERE unpriced) AS unpriced_calls,
           SUM(input_tokens) AS input_tokens, SUM(output_tokens) AS output_tokens,
           SUM(cache_read_input_tokens) AS cache_read_tokens,
           SUM(cache_write_input_tokens) AS cache_write_tokens
    FROM calls
    WHERE routine_id = $1 AND run_id IS NOT NULL
    GROUP BY routine_id, run_id
    ORDER BY COALESCE(SUM(usd) FILTER (WHERE count_usage), 0) DESC,
             COALESCE(SUM(usd), 0) DESC, run_id
    LIMIT $9
)
SELECT start.at AS "from!", partial.partial AS "partial!", kind AS "kind!", routine_id,
       direct, run_id, source, step,
       model, feature, day, runs AS "runs!", calls AS "calls!",
       ROUND(COALESCE(usd, 0) * 1000000)::bigint AS "cost_micros!",
       ROUND(COALESCE(counted_usd, 0) * 1000000)::bigint AS "counted_cost_micros!",
       ROUND(COALESCE(own_key_usd, 0) * 1000000)::bigint AS "own_key_cost_micros!",
       unpriced_calls AS "unpriced_calls!",
       COALESCE(input_tokens, 0)::bigint AS "input_tokens!",
       COALESCE(output_tokens, 0)::bigint AS "output_tokens!",
       COALESCE(cache_read_tokens, 0)::bigint AS "cache_read_tokens!",
       COALESCE(cache_write_tokens, 0)::bigint AS "cache_write_tokens!"
FROM (
    SELECT * FROM grouped
    UNION ALL
    SELECT * FROM heaviest
    UNION ALL
    -- Carries the start when nothing was spent.
    SELECT 'window', NULL::uuid, NULL::bool, NULL::uuid, NULL::text, NULL::smallint,
           NULL::text, NULL::text, NULL::date, 0::bigint, 0::bigint, NULL::float8,
           NULL::float8, NULL::float8, 0::bigint, NULL::numeric, NULL::numeric,
           NULL::numeric, NULL::numeric
) AS rows
CROSS JOIN start
CROSS JOIN partial
