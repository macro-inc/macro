# task_date_firings

The timer that fires when a task's due or start date arrives. It keeps a schedule of task
dates still ahead and hands each, as it arrives, to the `FiringHandler` its host composes
(today routines' "Task is due" and "Task starts" triggers, `scheduled_action`'s
`RoutineTaskDates`). `services/agent_harness_service` composes the consumer, sweeper,
`CurrentTasks`, `OwnerZones` and the handler. Precedent: calendar reminder firings in
`crates/calendar/calendar_events`. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

- `inbound/src/kafka_consumer.rs` reads `macro.properties` in its own group
  (`task-date-firings`, latest offset) and turns Due and Start Date writes into
  `DateChange`s.
- `core/src/schedule.rs` keeps one `task_date_firings` row per task date, never replaced
  by an older write (`set_at`).
- `inbound/src/sweeper.rs` runs `core/src/sweep.rs` on every instance: claim due rows
  (`FOR UPDATE SKIP LOCKED`, five-minute lease), re-read the task (`CurrentTasks`), then
  reschedule, drop or hand to the handler.

## Checks

- `cargo test -p task_date_firings_core -p task_date_firings_inbound -p task_date_firings_outbound` (repository tests need a migrated MacroDB).

## Gotchas

- Completed- and canceled-category tasks do not fire; classify from authoritative option metadata, not labels or builtin IDs. A task completed and reopened before its date still fires. Unknown metadata stays unfinished. Trash is checked only at the moment, so a task restored before its date fires.

- A whole-day date fires at `WHOLE_DAY_FIRE_HOUR` (9:00) in its owner's zone, else the zone
  it was picked in, else UTC. Only the sweep reads zones: the row first wakes at the
  earliest any zone's 9:00 can be (`TaskDate::wake_at`).
- The row is a schedule, not the truth: the sweep compares it with the task's current date
  (`TaskDate::same_as`) and reschedules silent changes. A removal without a time only makes
  the row due now (`recheck`).
- Rows cleared, closed, trashed, set after their moment, or missed by more than 30 minutes
  are dropped; lateness counts from the later of the moment and the row's wake.
- A failed firing keeps its claim and wake (`hold`), so retries never move lateness.
  Handlers may see a firing again: deduplicate on `TaskDateFiring::id` (UUIDv7 stamped with
  the moment).
- `minutes_before` is in the key and id for future offsets; nothing writes anything but 0.
- Don't hold row locks on due rows: `next_wake` still returns their wake, so every instance
  re-sweeps until the lock goes. Bulk writes skip unchanged rows before `ON CONFLICT`, which
  locks every row it meets (see
  `crates/macro_db/macro_db_client/migrations/20261201132354_backfill_task_date_firings_again.sql`).
