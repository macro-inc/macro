# time_tracking

## What it is

Part of Tasks: the time people log on a task, typed or with a running timer,
each task's Time logged total, and the sessions a person plans on a task.
Served over REST by `document_storage_service` at `/time`, and over GraphQL
for the web app through `crates/graphql/graphql_time_tracking`.

## Start here

- `core/src/models.rs`: the entry and timer rules, each one constant or one
  function (`MAX_ENTRY_MINUTES`, `TIMER_LIMIT`, `may_change_entry`,
  `finish_timer`), so a product decision changes one line.
- `core/src/service.rs`: permissions, the rollout gate, replays, and how a
  start stops and saves the running timer.
- `outbound/src/pg_time_repo.rs`: `time_entry`, `time_timer`, and the total.
- `inbound/src/axum_router.rs`: the REST routes and the typed error body.
- Planned sessions: `core/src/planned.rs` (their rules: length, start
  window, range caps, and the entry a logged session becomes),
  `core/src/service/planned.rs` (`PlannedSessionService`),
  `outbound/src/pg_time_repo/planned.rs`, and
  `inbound/src/axum_router/planned.rs` (`/time/planned`,
  `/time/tasks/{task_id}/planned`, `/time/planned/{session_id}` and its `/log`).
  The SDK's `PlannedSession` (`task.planTime`, `task.plannedSessions`,
  `macro.time.plannedSessions`) is how agents reach them; no chat tool does.
- `inbound/src/task_close_consumer.rs` (feature `consumer`, hosted by
  `document_storage_service`): releases a task's planned sessions when its
  Status becomes Completed or Canceled.
- `core/src/report.rs` + `report_service.rs`: reports over a period (a
  project's tasks, the caller's time, the caller's team), their caps
  (`MAX_PERIOD_DAYS`, `MAX_SCOPE_TASKS`, `MAX_EXPORT_ROWS`,
  `MAX_EXPORT_BYTES`) and the CSV export; `outbound/src/pg_report_repo.rs`
  and its `.sql` files hold the sums; `inbound/src/report_router.rs` serves
  `GET /time/summary` and `GET /time/export`, merged into the `/time` router.
- `inbound/src/toolset/`: `LogTime` and `ReadTimeEntries` for chat, channel
  bots and MCP (feature `toolset`); code mode uses the SDK's `task.logTime`
  and `task.timeEntries` and hides them.

## Scope

- Owns: `time_entry`, `time_timer`, `time_planned_session`, the reports over
  entries, the `macro.time_entries` events, the `time_logged` activity
  mapping (`core/src/activity.rs`), the `time_tracking_changed` gateway hint,
  and the only writes of the Time logged system property (`0x16`).
- Not here: the property's storage → `crates/databases/system_properties`
  (`time_logged`); the guard refusing other writes of it → `crates/databases/properties`.

## Boundaries

- Depends on: `entity_access` (receipts), `activity` (models only),
  `system_properties` (the total, and a project's tasks for reports),
  `feature_flags` and `connection_gateway_client`,
  `ai_toolset` (feature `toolset`), `macro_event_broker`, `macro_event_topics`,
  `properties` (its events only), `system_properties` and `kafka_util`
  (the inbound feature `consumer`).
- Used by: `services/document_storage_service` (the router, the task close
  consumer, and the activity consumer's `TimeEntryMacroEvent` arm), `crates/search/soup_realtime` (the events,
  mapped to a patch on the task), `crates/graphql/graphql_time_tracking`, `ai_tools`
  (the tools).

## Checks

- `cargo test -p time_tracking_core -p time_tracking_inbound -p time_tracking_outbound --all-features` (`SQLX_OFFLINE` unset).

## Gotchas

- Every entry write takes `pg_advisory_xact_lock` on
  `'time_entry:' || task_id`, then rewrites the total from the task's sum in
  the same transaction. Removing the lock fails
  `concurrent_writers_on_one_task_store_the_full_total`.
- A stopped timer's entry keeps the timer's id; that is what makes a stop sent
  twice, or by two devices, save one entry. Start and stop delete the exact
  timer row the domain read, so no timer advisory lock is needed.
- The day of an entry is chosen by the client (a timer's: its start in the
  stopping device's zone, UTC when none). Never derive it on read.
- Writes need `enable-time-tracking` for the caller (`outbound/src/rollout.rs`);
  a failed flag load is off. `document_storage_service` and `ai_tools` pick
  `LocalTimeTracking` (always on) for the local environment only, and
  `ai_tools` picks `TimeTrackingOff` on a host without a flag client.
- The tools mint the requesting user's receipt, never a bot's: the domain
  takes the author from an authenticated-user receipt, so an agent's entry
  is the person it acts for.
- Events carry the task's new total and never the note. Two grouped consumers
  read the topic, both at `InitialOffset::Latest`: `soup_realtime` refreshes
  the task's row on every event, and DSS's activity consumer records one
  `time_logged` activity per `time_entry.logged` (edits and deletes record
  none). Both deploy pipelines apply the `kafka-cluster` stack, which creates
  the topic. A consumer that starts before the topic exists logs one receive
  error for it and keeps reading its other topics; it takes the topic at its
  next metadata refresh (5 minutes at most), starting at the latest offset,
  so events published before then get no live patch or activity row.
- Every committed write also sends `time_tracking_changed`
  (`{ timer, taskId, plannedSessions }`) to all of the person's open sessions
  through the gateway: `timer` when their timer started, stopped or was
  discarded, `taskId` for the task whose entries or sessions changed, and
  `plannedSessions` when their sessions did (a stop that replaced the
  timer's session, a start that restored one, and a closed task's release,
  which tells each planner). It is a hint to read again,
  spawned on the event broker's shutdown tracker so the response never waits,
  and sent with the person in the request body (a failed request's error
  names its URL). Replayed logs, starts and stops and refused writes send
  nothing; a discard always sends one, since the repository does not say
  whether a timer was there. The agent tools send it too: `ai_tools` gives
  them the same gateway adapter on the host's event broker tracker.
- Reports resolve their scope first (a project's tasks from its Project
  property, or the tasks the people logged on in the period), stop at 5,000
  tasks (`complete: false`), keep the caller's visible ones in one
  `generate_document_view_access_receipts` call, look up the live ones (and
  their names, for the export) by id, then sum `time_entry` alone. The
  access check keeps trashed documents; joining `"Document"` in the sums let
  the planner hash the whole table.
  Team is `team_user` read directly, as calendar's team view does: the
  caller's teammates and the caller (a person has at most one team).
- Summaries read the primary (`ReportRead::Latest`): the screens read them
  again after each change, and the replica lags by seconds. Exports read the
  replica. Every report transaction sets a five-second statement timeout and
  `plan_cache_mode = force_custom_plan`: generic plans of these statements,
  which take 1 to 5,000 ids and a grouping per request, read ten to eighty
  times the rows on a 2-million-entry seed.
- Reports, like a task's entry list, answer with the rollout off.
- A planned session is the person's alone and is never logged time: nothing
  sums `time_planned_session`, so its writes take no task lock. Planning
  needs edit access to the task; reading, moving and removing need the
  planner and view access, and anyone else gets not found. Logging one is an
  entry write that keeps the session's id: it deletes the session (only if
  it is unchanged since it was read, else it reads again, three times at
  most) and inserts the entry under the task lock in one transaction, so a
  replay returns the same entry and Time logged moves once.
- The lists of one person's sessions and entries run under a five-second
  statement timeout. A task's sessions for its Time panel force a generic
  plan: with statistics that have not seen how much a person planned, a
  custom plan read every session of theirs through
  `time_planned_session_user_start` to find a task's (100,000 rows for an
  empty page on a seed), where the generic plan reads three pages through
  the task's index. With `from`, the start bounds that index range one
  longest session earlier and the end is tested on the rows it reaches, as
  the span read does.
- A timer started from a planned session (`plannedSessionId`, the person's
  own, on the same task) stores the link in `time_timer.planned_session_id`.
  A stop that saves an entry deletes the session in the entry's transaction,
  so the entry takes its place; a stop under half a minute and a discard
  leave the session. The start checks the session `FOR SHARE` after a
  stopped previous timer replaced its own, so restarting from the session
  that stop just replaced is refused as not found and changes nothing.
  Removing the session while the timer runs unlinks it (`ON DELETE SET
  NULL`); the stop then replaces nothing.
- A start that stopped a timer started from a session returns that session
  as it stood (`stopped_replaced_session`: id and span). Undo on the switch
  starts the stopped task's timer again with it as `restore_session`, never
  with `planned_session_id`: in the start's transaction the session is
  planned again under its id (`ON CONFLICT DO NOTHING`, so an existing one is
  kept) over the same span, checked by the span rules, then linked like any
  start from a session. An id an entry already has, or a session of another
  person or task, is refused as not found and starts nothing.
- A task closes when an `EntityPropertyUpdated` sets its Status to Completed
  or Canceled (a value saved again unchanged closes nothing). The consumer
  (group `time-tracking-planned-sessions`, `InitialOffset::Latest`, so tasks
  closed before it existed keep their sessions) deletes the task's sessions
  that start after the change, everyone's, under the five-second statement
  timeout, and hints each planner. It locks the task's timers first: a stop
  locks its timer, then deletes its session, while the delete locks sessions,
  then clears their timers' links, so without that lock the two deadlock
  (`a_release_waits_for_a_stop_replacing_one_of_its_sessions`). Then it
  reads the task's Status row `FOR SHARE` and releases nothing unless that
  row is still Completed or Canceled, counting from the later of the event's
  time and the row's `updated_at`: a close read late (the consumer behind, or
  restarted from an older commit) can't take sessions planned after a reopen,
  nor ones under way when the task closed again
  (`an_old_close_spares_sessions_planned_after_the_task_reopened`). Started
  sessions and logged time stay;
  reopening the task restores nothing. A release that keeps failing stops
  the consumer, which DSS restarts from the last commit.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/rust/db.md`,
  `.agents/rules/observability.md` · Skill: `cloud-storage-hexagonal-architecture`
