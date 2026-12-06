-- The backfill in 20261201034809_task_date_firings, run again now that the
-- consumer of property events is live. Its consumer group started at the
-- latest offset, so a date set between that backfill and the consumer joining
-- has no row yet, and a date moved in that window still has its old row.
-- Rows the consumer wrote from a newer value are kept, and an unchanged row,
-- with the wake and claim the sweep gave it, is left as it is. The casts sit
-- behind CASE so a malformed value is skipped, never cast: the planner may
-- test other conditions before the format checks.
INSERT INTO task_date_firings (task_id, date_kind, date_at, has_time, set_at, wake_at)
SELECT dated.task_id,
       dated.date_kind,
       dated.date_at,
       dated.has_time,
       dated.set_at,
       CASE WHEN dated.has_time THEN dated.date_at ELSE dated.date_at - interval '15 hours' END
FROM (
    SELECT CASE
               WHEN property.entity_id ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
               THEN property.entity_id::uuid
           END AS task_id,
           CASE property.property_definition_id
               WHEN '00000001-0000-0000-0000-000000000004' THEN 'due'
               ELSE 'start'
           END AS date_kind,
           CASE
               WHEN property.values ->> 'value' ~ '^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d+)?(Z|[+-]\d{2}:\d{2})$'
               THEN (property.values ->> 'value')::timestamptz
           END AS date_at,
           coalesce(property.values -> 'has_time' = 'true'::jsonb, false) AS has_time,
           property.updated_at AS set_at
    FROM entity_properties AS property
    WHERE property.property_definition_id IN (
              '00000001-0000-0000-0000-000000000004',
              '00000001-0000-0000-0000-000000000015'
          )
      AND property.entity_type = 'TASK'
      AND property.values ->> 'type' = 'Date'
) AS dated
WHERE dated.task_id IS NOT NULL
  AND dated.date_at IS NOT NULL
  -- A whole-day date's 9:00 is at most 10 hours after its stored instant
  -- (9, and one more on a day the end of daylight saving time lengthens).
  AND dated.date_at + CASE WHEN dated.has_time THEN interval '0' ELSE interval '10 hours' END > now()
  -- Skip rows already as new as the date, rather than leave them to the
  -- conflict filter: ON CONFLICT locks every row it meets until this commits,
  -- and the sweep, which skips locked rows, would keep waking for a due one.
  AND NOT EXISTS (
      SELECT
      FROM task_date_firings AS firing
      WHERE firing.task_id = dated.task_id
        AND firing.date_kind = dated.date_kind
        AND firing.minutes_before = 0
        AND firing.set_at >= dated.set_at
  )
ON CONFLICT (task_id, date_kind, minutes_before) DO UPDATE
SET date_at = EXCLUDED.date_at,
    has_time = EXCLUDED.has_time,
    set_at = EXCLUDED.set_at,
    wake_at = EXCLUDED.wake_at,
    claim_token = NULL,
    claimed_at = NULL
WHERE task_date_firings.set_at < EXCLUDED.set_at;
