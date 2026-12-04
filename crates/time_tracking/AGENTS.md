# time_tracking

## What it is

Part of Tasks: time people log on a task (typed or with a running timer), each
task's Time logged total, sessions a person plans on a task, and reports. Served
over REST by `document_storage_service` at `/time` and over GraphQL through
`crates/graphql_time_tracking`.

## Start here

- `src/domain/models.rs`: entry and timer rules, each one constant or function,
  so a product decision changes one line.
- `src/domain/service.rs`: permissions, the rollout gate, replays, timers.
- `src/domain/planned.rs`: planned sessions and the entry a logged one becomes.
- `src/domain/report.rs`: report scopes, caps and the CSV export.
- `src/outbound/pg_time_repo.rs`: `time_entry`, `time_timer` and the total.
- `src/inbound/task_close_consumer.rs`: releases a closed task's planned sessions.

## Scope

- Owns: `time_entry`, `time_timer`, `time_planned_session`, reports, the
  `macro.time_entries` events, the `time_logged` activity mapping, the
  `time_tracking_changed` gateway hint, and the only writes of the Time logged
  system property.
- Not here: that property's storage → `crates/system_properties`; the guard
  refusing other writes of it → `crates/properties`.

## Boundaries

- Depends on: `entity_access`, `system_properties`, `feature_flags`,
  `connection_gateway_client`, `macro_event_broker`, `ai_toolset` (feature
  `toolset`), `kafka_util` (feature `consumer`).
- Used by: `services/document_storage_service`, `crates/soup_realtime`,
  `crates/graphql_time_tracking`, `crates/ai_tools`.

## Checks

- `cargo test -p time_tracking --all-features` (`SQLX_OFFLINE` unset).

## Gotchas

- Every entry write takes `pg_advisory_xact_lock('time_entry:' || task_id)` and
  rewrites the total from the task's sum in the same transaction
  (`concurrent_writers_on_one_task_store_the_full_total`).
- A stopped timer's entry keeps the timer's id, so a stop sent twice or from two
  devices saves one entry; logging a planned session keeps the session's id.
- The client chooses an entry's day (a timer's start in the stopping device's
  zone); never derive it on read.
- Writes need `enable-time-tracking` (a failed flag load is off); reports and
  entry lists answer with it off. Only the local environment is always on.
- Tools mint the requesting user's receipt, never a bot's, so an agent's entry
  is the person it acts for.
- Events carry the new total, never the note. Their consumers start at the
  latest offset: events published before a consumer sees the topic get no live
  patch or activity row.
- Reports sum `time_entry` alone after resolving their scope by id, under a 5 s
  timeout and `plan_cache_mode = force_custom_plan`; joining `"Document"` hashed
  the whole table. Summaries read the primary, exports the replica.
- A task's planned-session list forces a generic plan (a custom plan read every
  session of the person); with `from`, start bounds the task index one longest
  session earlier and tests end on reached rows.
- The task close consumer locks the task's timers before deleting sessions, or
  it deadlocks with a stop
  (`a_release_waits_for_a_stop_replacing_one_of_its_sessions`), and re-reads
  Status so a late close spares sessions planned after a reopen.
- Planned sessions are never summed as logged time and belong to their planner
  alone; others get not found. Undo on a timer switch passes
  `stopped_replaced_session` as `restore_session` (never `planned_session_id`)
  so the session is re-planned in the start transaction before linking.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/rust/db.md`,
  `.agents/rules/observability.md`
- Skill: `cloud-storage-hexagonal-architecture`
