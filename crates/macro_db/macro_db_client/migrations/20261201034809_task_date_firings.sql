-- The timer behind "Task is due" and "Task starts": one row per task due or
-- start date still ahead, kept current from property events by
-- crates/task_date_firings, claimed by its sweep when it comes due and deleted
-- once it fires, so the table never holds more than the dates to come.
--
-- The row is a schedule, not the truth: when it comes due the sweep reads the
-- task's current date, status and owner again (by id, never by date), so a
-- row an event never corrected cannot fire at a stale time.
--
-- Rows are dropped once handled and never outlive their date by more than
-- the sweep's lateness bound, so the table has no foreign key to its task: a
-- task deleted outright leaves its row until the sweep finds the task gone.
CREATE TABLE task_date_firings (
    task_id uuid NOT NULL,
    date_kind text NOT NULL CHECK (date_kind IN ('due', 'start')),
    -- How long before the date it fires. Always 0 until offsets such as
    -- "a day before" exist; in the key so each offset is a firing of its own.
    minutes_before integer NOT NULL DEFAULT 0 CHECK (minutes_before >= 0),
    -- The date as last written, and whether it carries a time of day.
    date_at timestamptz NOT NULL,
    has_time boolean NOT NULL,
    -- When that value was set (the property row's updated_at). An older
    -- write never replaces the row, and a date set after its moment never fires.
    set_at timestamptz NOT NULL,
    -- When the sweep next looks at the row: the moment itself for a date with
    -- a time; for a whole-day date, which fires at 9:00 in its owner's time
    -- zone, the earliest that can be (date_at - 15 hours), after which the
    -- sweep moves it to the exact moment.
    wake_at timestamptz NOT NULL,
    -- The sweep's claim, so one instance handles each firing; a claim older
    -- than the sweep's lease is taken over.
    claim_token uuid,
    claimed_at timestamptz,
    PRIMARY KEY (task_id, date_kind, minutes_before)
);

-- The sweep's due scan and its next wake.
CREATE INDEX task_date_firings_wake_idx ON task_date_firings (wake_at);

-- Dates already set and still ahead. Idempotent: a row the consumer wrote
-- from a newer value is kept, so this statement can run again once the
-- consumer is live to pick up dates set while this release deployed. The
-- casts sit behind CASE so a malformed value is skipped, never cast: the
-- planner may test other conditions before the format checks.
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
ON CONFLICT (task_id, date_kind, minutes_before) DO UPDATE
SET date_at = EXCLUDED.date_at,
    has_time = EXCLUDED.has_time,
    set_at = EXCLUDED.set_at,
    wake_at = EXCLUDED.wake_at,
    claim_token = NULL,
    claimed_at = NULL
WHERE task_date_firings.set_at < EXCLUDED.set_at;
