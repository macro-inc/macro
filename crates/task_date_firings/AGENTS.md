# task_date_firings

## What it is

Part of Tasks and routines: the timer that fires when a task's due or start
date arrives. It keeps a schedule of the task dates still ahead and hands each
one, as it arrives, to the handler its host composes: routines' "Task is due"
and "Task starts" triggers today (`scheduled_action`'s `RoutineTaskDates`), and
the due-date notification after it.

## How it works

- `inbound/kafka_consumer.rs` reads `macro.properties` in its own group
  (`task-date-firings`, from the latest offset) and turns every write to a
  task's Due Date or Start Date, whoever made it, into a `DateChange`.
- `domain/schedule.rs` writes it to `task_date_firings`: one row per task date,
  never replaced by an older write (`set_at`), dropped when cleared or set after
  its moment, and wakes this process's sweep for a date due within 30 s. A
  removal whose event carries no time (a deleted property, a task's properties
  cleared) can't be ordered against a newer set, so it only makes the row due
  now (`recheck`) and the sweep drops it if the task no longer has the date.
- `inbound/sweeper.rs` runs `domain/sweep.rs` on every instance: claim due rows
  (`FOR UPDATE SKIP LOCKED`, a five-minute lease), read the task again by id
  (`CurrentTasks`), reschedule what is still ahead, drop what was cleared,
  closed, trashed, set after its moment or missed by more than 30 minutes, and
  hand the rest to the `FiringHandler`. It sleeps until the next wake time, at
  most 30 s, or until the consumer wakes it. A failed firing keeps its claim,
  restamped so the lease lapses after 30 s (`hold`), and its wake, so retries
  never move the moment lateness counts from.

## Start here

- `src/domain/models.rs`: when a date fires (`TaskDate::fires_at`), the bounds
  and `TaskDateFiring::id`.
- `src/domain/sweep.rs`: every outcome of a claimed row.

## Boundaries

- Depends on: `properties` (events and the `WholeDayDates` port),
  `models_properties`,
  `system_properties`, `kafka_util`, `macro_event_broker`.
- Used by: `services/agent_harness_service` (composes the consumer, the
  sweeper, `CurrentTasks` over documents and properties, `OwnerZones` over the
  calendar's time zone resolver, and the routines handler), `scheduled_action` (the handler).

## Checks

- `cargo test -p task_date_firings` (`SQLX_OFFLINE` unset; the repository
  tests need a migrated MacroDB).

## Gotchas

- A whole-day date fires at 9:00 (`WHOLE_DAY_FIRE_HOUR`) on the day it shows
  as in its owner's zone (their default time zone setting, else their primary
  calendar's). Without one, at 9:00 in the zone it
  was picked in, read from the instant being that zone's 00:00 or 23:59:59.999
  (how the web app stores whole-day dates), else UTC. Only the sweep reads the
  zone: a whole-day row first wakes at the earliest any zone's 9:00 can be
  (`TaskDate::wake_at`), then moves to the exact moment. Lateness counts from
  the later of the moment and the row's wake, so an owner who moves to an
  earlier zone after that still gets the date when the sweep wakes.
- A whole day held at 00:00 UTC (`TaskDate::is_stored_day`) names its date
  for every viewer. For an owner with `enable-whole-day-dates`
  (`FiringSweep::with_whole_day_dates`) it fires at 9:00 on that date in
  their zone. For everyone else it fires on the day its instant falls on, as
  before: a day early west of UTC. The sweep asks the rollout only when it
  would move the moment (owners west of UTC). A row first claimed at its
  planned moment asks again, so a row planned before the rollout changed
  moves, but never to a moment already past: turned off, a row planned for
  the date itself still fires then. A retry (`ClaimedFiring::retry`: claimed
  before and not released since) keeps the moment it was woken for, and a
  row about to fire for a moment later than its wake (first reached after
  it) saves that moment as its wake (`pin`) before the handler runs, so a
  retry fires under the same `TaskDateFiring::id` whatever the rollout
  answers by then. A row whose pin finds the claim gone is left to what
  replaced it (`Superseded`). Two limits: a row put back after an error
  before the handler ran, or whose sweep stopped mid-round, is a retry too,
  so it keeps a moment planned before the rollout changed; and a retry works
  its moment out from the owner's zone again, so a zone change between
  attempt and retry can change it (an earlier moment is never pinned, since
  lateness counts from the wake).
  `latest_fire` allows such a value 22 hours
  (9:00 at UTC-12, plus a daylight saving hour) whatever the flag, since the
  sweep re-checks each row exactly.
- The row is a schedule, not the truth: the sweep compares it with the task's
  current date (within a millisecond, `TaskDate::same_as`) and reschedules a
  date changed without an event as if set then.
- Completed- and canceled-category tasks do not fire; classify from authoritative option metadata, not labels or builtin IDs. A task completed and reopened before its date still fires. Unknown metadata stays unfinished. Trash is checked only at the moment, so a task restored before its date fires.
- A handler may get the same firing again after a failure, a crash or a lost
  lease; `TaskDateFiring::id` (a UUIDv7 stamped with the moment) is the key it
  deduplicates on.
- `minutes_before` is in the key and the id for offsets such as "a day
  before"; nothing writes anything but 0 yet.
- The migration that created the table backfilled dates already set
  (`20261201034809_task_date_firings.sql`), and
  `20261201132354_backfill_task_date_firings_again.sql` ran it again once the
  consumer was live, for dates set while the first release deployed. Both keep
  newer rows.
- Don't hold row locks on due rows: the claim skips locked rows, but
  `next_wake` still returns their wake, so every instance sweeps again at once
  until the lock goes. A statement that writes the table in bulk skips rows it
  won't change before `ON CONFLICT`, which locks every row it meets (see the
  second backfill).

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/observability.md`
- Precedent: calendar reminder firings in `crates/calendar_events`.
