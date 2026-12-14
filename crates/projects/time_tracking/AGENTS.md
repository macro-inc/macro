# time_tracking

Time logged on tasks (typed or by timer), each task's Time logged total,
planned sessions and reports; REST at `/time` in `document_storage_service`,
GraphQL through `crates/graphql/graphql_time_tracking`. This crate is the only writer
of the Time logged system property (`crates/databases/properties` refuses other writes).
Entry and timer rules are one constant or function each in
`core/src/models.rs`. Check: `just rust-test -p time_tracking_core -p time_tracking_inbound -p time_tracking_outbound --all-features`. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Gotchas

- Every entry write takes `pg_advisory_xact_lock('time_entry:' || task_id)` and
  rewrites the total from the task's sum in the same transaction.
- A stopped timer's entry keeps the timer's id, so a stop sent twice or from
  two devices saves one entry; a logged planned session keeps its id.
- The client chooses an entry's day (a timer's start in the stopping device's
  zone); never derive it on read.
- Writes need `enable-time-tracking` (a failed flag load is off); reports and
  entry lists answer with it off.
- Tools mint the requesting user's receipt, never a bot's.
- Events carry the new total, never the note. Consumers start at the latest
  offset: events published before a consumer sees the topic get no live patch
  or activity row.
- Reports sum `time_entry` alone after resolving scope by id, under a 5 s
  timeout and `plan_cache_mode = force_custom_plan`; joining `"Document"` hashed
  the whole table. Summaries read the primary, exports the replica.
- A task's planned-session list forces a generic plan (a custom plan read every
  session of the person); with `from`, start bounds the index one longest
  session earlier.
- The task close consumer hands every Status change to the release, which
  decides closedness by the stored Status group (`status_option_group`), locks the
  task's timers before deleting sessions, or it deadlocks with a stop, and
  re-reads Status so a late close spares sessions planned after a reopen.
- Planned sessions are never summed as logged time and belong to their planner
  alone; others get not found. Undo on a timer switch passes
  `stopped_replaced_session` as `restore_session` (never
  `planned_session_id`), re-planning it in the start transaction.
