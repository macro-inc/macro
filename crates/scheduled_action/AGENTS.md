# scheduled_action

Routines: scheduled and event-triggered automations (cron, one-off, Kafka,
Jev-gated events) with code/agent steps, run history, drafting, suggestions,
templates and sub-routines. Hosted by
`services/agent_harness_service/src/scheduling.rs`; check `TODO.md` first.

## Checks

- `cargo test -p scheduled_action` (`SQLX_OFFLINE` unset).
- Drafting quality: the bench in [bench/README.md](bench/README.md).

## Gotchas

- New config fields need `#[serde(default)]` in `ActionConfiguration`, an
  `Option` in `ActionConfigurationUpdate` keeping the stored value, and updates
  in `pg_scheduled_action_repo.rs` plus `pg_event_run_repo.rs` (the event-run
  claim builds its own `ScheduledAction`).
- `EventReference` rejects unknown keys, and one unreadable row fails a whole
  page of pending runs on an older replica. Write a new key only when set, and
  flag a new event name on only once every replica knows it.
- An event stamped with a `routine_id`, or a label event marked `automated`,
  never starts a routine (`IncomingEvent::normalize`), so routines can't loop.
- Only a person enables `dangerously_operate_as_user`: programs get
  `OwnerIdentityNeedsPerson`, and model rewrites never touch such code.
- Reads and writes are owner-scoped: no grant is a 401, another owner's routine
  a 404. Inbox delegation and audience rules are never access grants.
- An event starts a run only through its owner's relationship with the entity
  (`outbound/event_access.rs`), never a public link or an unjoined public
  channel; admission and dispatch both check it (`tests/event_routines.rs`).
- Postgres text and `jsonb` can't hold U+0000: saving refuses it, and new
  `jsonb` writes of run or agent output go through `outbound/stored_json.rs`.
- The active-routine cap takes a per-owner advisory lock and a bounded count on
  `scheduled_action_active_owner_idx`; only writes that activate are checked.
- A past `once` trigger runs on save unless the stored routine consumed it, so
  edits and re-enabling never re-run it.
- Stops reach every instance through Postgres `NOTIFY`; one sent while a
  listener reconnects is lost.
- `template_id` is a plain pointer, not a foreign key.
- Dispatchers log only refused run kind and app count (app names are owner config).
- Routine usage reads (`src/domain/usage.rs`) enforce a per-path row budget;
  keep it, or frequent routines scan hundreds of thousands of `ai_usage` rows.

Related: [routine suggestions](../../docs/runbooks/routine-suggestions.md) ·
[GitHub App](../github/README.md) · `crates/email/AGENTS.md` (label events).
