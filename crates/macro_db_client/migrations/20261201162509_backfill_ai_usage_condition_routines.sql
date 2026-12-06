-- no-transaction

-- Stamp event-condition checks recorded before checks carried their routine
-- (`automation` rows whose entity is a routine, written since 2026-10-06)
-- with the routine and its root, so routine usage counts them. Their runs
-- are unknown and stay NULL; rows of deleted routines stay unstamped.
-- ai_usage ids are UUIDv7, so walking the primary key from the first id of
-- 2026-10-06 visits rows in the order they were written. Each batch reads
-- the next 5,000 rows through the primary key, updates the eligible ones by
-- id and commits, so none holds row locks for long and no step depends on
-- statistics about features or entities: with those out of date, a filter
-- on the feature reads every automation row once per batch. It stops at the
-- ids of the moment it started. A rerun rewrites only unstamped rows.
-- Keep this file a single statement: COMMIT inside DO needs a top-level call.
DO $$
DECLARE
    -- The smallest UUIDv7 of a millisecond: its 48-bit Unix time, then zeros.
    cursor_id uuid := (
        SELECT (substr(ms, 1, 8) || '-' || substr(ms, 9, 4) || '-0000-0000-000000000000')::uuid
        FROM (
            SELECT lpad(to_hex((extract(epoch FROM timestamptz '2026-10-06 00:00:00+00')
                * 1000)::bigint), 12, '0') AS ms
        ) AS start
    );
    stop_id CONSTANT uuid := (
        SELECT (substr(ms, 1, 8) || '-' || substr(ms, 9, 4) || '-0000-0000-000000000000')::uuid
        FROM (
            SELECT lpad(to_hex((extract(epoch FROM clock_timestamp()) * 1000)::bigint + 1),
                12, '0') AS ms
        ) AS stop
    );
    last_id uuid;
BEGIN
    LOOP
        PERFORM set_config('lock_timeout', '5s', true);

        WITH batch AS MATERIALIZED (
            SELECT u.id, u.feature, u.entity, u.routine_root_id
            FROM ai_usage AS u
            WHERE u.id > cursor_id AND u.id < stop_id
            ORDER BY u.id
            LIMIT 5000
        ), stamped AS (
            UPDATE ai_usage AS u
            SET routine_id = a.id,
                routine_root_id = COALESCE(a.parent_id, a.id)
            FROM batch AS b
            JOIN scheduled_action AS a ON a.id = b.entity
            WHERE u.id = b.id
              AND b.feature = 'automation'
              AND b.routine_root_id IS NULL
              AND u.routine_root_id IS NULL
        )
        SELECT b.id INTO last_id FROM batch AS b ORDER BY b.id DESC LIMIT 1;
        EXIT WHEN last_id IS NULL;

        COMMIT;
        cursor_id := last_id;
    END LOOP;
END;
$$;
