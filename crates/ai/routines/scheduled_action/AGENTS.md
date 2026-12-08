# scheduled_action

Routines: scheduled and event-triggered automations (cron, one-off, Kafka and
Jev-gated events) that run code and agent steps, plus run history, drafting,
suggestions, templates and sub-routines. No binary:
`services/agent_harness_service/src/scheduling.rs` hosts it. Check `TODO.md`
before treating a gap as unintentional. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Checks

- `cargo test -p scheduled_action_core -p scheduled_action_inbound -p scheduled_action_outbound` (`SQLX_OFFLINE` unset).
- Drafting quality: the bench in [bench/README.md](bench/README.md).

## Gotchas

- A new configuration field needs `#[serde(default)]` in
  `ActionConfiguration`, an `Option` in `ActionConfigurationUpdate` that keeps
  the stored value, and every query in `pg_scheduled_action_repo.rs` plus the
  event-run claim in `pg_event_run_repo.rs`, which builds its own
  `ScheduledAction`.
- `EventReference` rejects unknown keys, and one unreadable row fails a whole
  page of pending runs on an older replica. Write a new key only when set, and
  flag a new event name on only once every replica knows it.
- Cascades (`core/src/cascade.rs`): intake refuses a routine already in the
  event's chain and caps chains; a new event producer must stamp its envelope
  (`capture`, `scope_event`) before routines take its events.
- Only a person makes a routine write as its owner
  (`dangerously_operate_as_user`): programs get `OwnerIdentityNeedsPerson`, and
  model rewrites never touch such code.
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
  listener reconnects is lost. `template_id` is a plain pointer, not a foreign key.
- Dispatchers log a refused run's kind and app count only (app names are config).
- Routine usage reads (`core/src/usage.rs`) stop at a row budget per path;
  keep it, or frequent routines read huge `ai_usage` ranges per request.

## Related

- [Suggestions runbook](../../../../docs/runbooks/routine-suggestions.md),
  [GitHub App setup](../../../integrations/github/README.md), `crates/email/AGENTS.md` (labels)
