# task_date_firings

## What it is

Part of Tasks and routines: the timer that fires when a task's due or start
date arrives. It keeps a schedule of task dates still ahead and hands each,
as it arrives, to the handler its host composes (today routines' "Task is
due" and "Task starts" triggers, `scheduled_action`'s `RoutineTaskDates`).

- `src/inbound/kafka_consumer.rs` reads `macro.properties` in its own group
  (`task-date-firings`, latest offset) and turns Due and Start Date writes
  into `DateChange`s.
- `src/domain/schedule.rs` keeps one `task_date_firings` row per task date,
  never replaced by an older write (`set_at`).
- `src/inbound/sweeper.rs` runs `src/domain/sweep.rs` on every instance:
  claim due rows (`FOR UPDATE SKIP LOCKED`, five-minute lease), re-read the
  task (`CurrentTasks`), reschedule, drop or hand to the `FiringHandler`.

## Start here

- `src/domain/models.rs`: when a date fires (`TaskDate::fires_at`), the
  bounds and `TaskDateFiring::id`.
- `src/domain/sweep.rs`: every outcome of a claimed row.
- `src/outbound/pg_firing_repo.rs`: the table's queries.

## Boundaries

- Depends on: `properties` (events and the `WholeDayDates` port),
  `models_properties`,
  `system_properties`, `kafka_util`, `macro_event_broker`.
- Used by: `services/agent_harness_service` (composes the consumer, sweeper,
  `CurrentTasks`, `OwnerZones` and the routines handler) and
  `scheduled_action` (the handler).

## Checks

- `cargo test -p task_date_firings` (repository tests need a migrated
  MacroDB).

## Gotchas

- A whole-day date fires at `WHOLE_DAY_FIRE_HOUR` (9:00) in its owner's zone,
  else the zone it was picked in, else UTC. Only the sweep reads zones: the
  row first wakes at the earliest any zone's 9:00 can be (`TaskDate::wake_at`).
- The row is a schedule, not the truth: the sweep compares it with the
  task's current date (`TaskDate::same_as`) and reschedules silent changes.
  A removal without a time only makes the row due now (`recheck`).
- Rows cleared, closed, trashed, set after their moment, or missed by more
  than 30 minutes are dropped; lateness counts from the later of the moment
  and the row's wake.
- A failed firing keeps its claim and wake (`hold`), so retries never move
  lateness. Handlers may see a firing again: deduplicate on
  `TaskDateFiring::id` (UUIDv7 stamped with the moment).
- `minutes_before` is in the key and id for future offsets; nothing writes
  anything but 0 yet.
- Don't hold row locks on due rows: `next_wake` still returns their wake, so
  every instance re-sweeps until the lock goes. Bulk writes skip unchanged
  rows before `ON CONFLICT`, which locks every row it meets (see
  `crates/macro_db_client/migrations/20261201132354_backfill_task_date_firings_again.sql`).

## Related

- `.agents/rules/rust/architecture.md`, `.agents/rules/observability.md`
- Precedent: calendar reminder firings in `crates/calendar_events`
