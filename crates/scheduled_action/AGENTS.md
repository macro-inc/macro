# scheduled_action

## What it is

Routines for agent sessions: scheduled and event-triggered automations (cron,
one-off, Kafka/Jev-gated events) that run a program of code and agent steps,
plus run history, AI drafting, suggestions, templates and sub-routines.
No binary: `services/agent_harness_service/src/scheduling.rs` hosts it.

## Start here

- `src/domain/service.rs` + `src/domain/ports.rs`: the service and its ports.
- `src/domain/event_trigger.rs`: how an event becomes a dispatched run.
- `src/domain/program_runner.rs`: runs a routine's code and agent steps.
- `src/domain/code_upgrade.rs`: re-checks and rewrites code for a new SDK.
- `src/domain/drafts.rs`: AI drafting in a hidden agent session.
- `src/outbound/pg_polling_dispatcher.rs`: claims and runs due work.

## Scope

- Owns: routine CRUD, dispatch, run history, stops, templates, drafts and
  suggestions, live updates over the connection gateway.
- Not here: the agent turn → `crates/agent_session`; step catalog and SDK
  version → `crates/routine_program`; Jev conditions → `crates/jev`;
  task date timers → `crates/task_date_firings`; config →
  `services/agent_harness_service/src/scheduling/config.rs`.

## Recipes

- Add an event trigger source: `src/domain/event_trigger.rs` →
  `src/inbound/kafka_consumer.rs` → `src/outbound/event_content.rs`.
- Add an API route: `src/domain/service.rs` → `src/inbound/axum_router.rs` →
  `src/swagger.rs`.
- Change dispatch: `src/outbound/pg_polling_dispatcher.rs` /
  `src/outbound/tokio_dispatcher.rs` → `src/domain/execution.rs`.

## Checks

- `cargo test -p scheduled_action` (`SQLX_OFFLINE` unset).
- Drafting quality: the bench in [bench/README.md](bench/README.md).

## Gotchas

- A new configuration field needs `#[serde(default)]` in `ActionConfiguration`,
  an `Option` in `ActionConfigurationUpdate` that keeps the stored value, and
  every query in `src/outbound/pg_scheduled_action_repo.rs` plus the event-run
  claim in `src/outbound/pg_event_run_repo.rs`, which builds its own
  `ScheduledAction`.
- `EventReference` rejects unknown keys, and one unreadable row fails the whole
  page of pending runs on an older replica. Write a new key only when set, and
  enable a flag for a new event name only once every replica knows it.
- An event stamped with a `routine_id`, or a label event marked `automated`,
  never starts a routine (`IncomingEvent::normalize`), so routines can't loop.
- Only a person makes a routine write as its owner
  (`dangerously_operate_as_user`): programs are refused
  (`OwnerIdentityNeedsPerson`), and model rewrites never touch such code.
- Reads and writes are owner-scoped: no grant is a 401, another owner's routine
  a 404. Inbox delegation and other audience rules are never access grants.
- Postgres text and `jsonb` can't hold U+0000: saving refuses it, and any new
  `jsonb` write of run or agent output goes through `src/outbound/stored_json.rs`.
- The active-routine cap (`src/domain/routine_limit.rs`) takes a per-owner
  advisory lock and a bounded count on `scheduled_action_active_owner_idx`;
  only writes that make a routine active are checked.
- A past `once` trigger runs on save unless the stored routine already consumed
  it, so edits and re-enabling never re-run it.
- Stops reach every instance through Postgres `NOTIFY`; one sent while a
  listener reconnects is lost.
- `template_id` is a plain pointer, not a foreign key.
- Dispatchers log a refused run's kind and app count only: app names are the
  owner's configuration.
- Check `TODO.md` before treating a gap as unintentional.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/rust/guardrails.md`
- Docs: [routine suggestions runbook](../../docs/runbooks/routine-suggestions.md),
  [GitHub App setup](../github/README.md), `crates/email/AGENTS.md` (label events)
