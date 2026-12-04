# agent_session

## What it is

Agent sessions: the session entity every agent-harness consumer talks to. It
owns lifecycle, control, sharing, the session log and queue, naming,
archiving, and the Postgres, HTTP and Kafka surfaces over them.

## Start here

- `src/domain/service.rs`, `src/domain/ports.rs`: the session service.
- `src/domain/lifecycle.rs`, `src/domain/model.rs`: states and the entity.
- `src/domain/control.rs`, `src/domain/turn_state.rs`: control commands and
  per-turn state, including held tool-call approvals.
- `src/domain/notifications.rs`: typed system events and their outbox.
- `src/inbound/axum_router.rs`, `src/inbound/toolset/`: HTTP routes and tools.
- `src/outbound/postgres.rs`: the session repository.

## Scope

- Owns: session identity, lifecycle, audience, credentials, pull request and
  task links, auto-archive, retitling, activity summaries.
- Not here: runtimes and containers → `crates/agent_harness`,
  `crates/agent_inmem`; diffs → `crates/agent_changes`; the ACP wire format →
  `crates/agent_runtime_protocol`; the log fold → `crates/folds/agent_fold`.

## Boundaries

- Depends on: `agent_runtime_protocol`, `agent_fold`, `jev`, `teams`,
  `macro_authorization`.
- Used by: `agent_harness`, `agent_inmem`, `agent_trigger`, `ai_tools`,
  `soup_realtime`, `search_service`, the cloud-agent crates.

## Checks

- `cargo test -p agent_session`

## Gotchas

- MCP credentials never enter the log: storage and readers go through
  `agent_fold::domain::log::redact_stored_frame`. A new server-to-runtime
  method is stored without params until it joins `STORED_WHOLE_METHODS`; add
  only methods whose params hold no credential.
- Only a directly authenticated person with edit access answers permissions
  and elicitations; programs and runtimes never do.
- A program's or routine's prompt records `PrompterKind::Program`: the user's
  access, never the user's decision. Unknown stored kinds decode as `System`
  (no owner access); an edit keeps the less trusted kind.
- Never expose notification metadata through public controls. History reads
  test `agent_session.has_trusted_notifications`, never the log's JSON.
- A writer without a claim appends through `create_projected_if_current` and
  refolds on refusal, or it overwrites the actor's turn state. The fenced log
  writer, Cursor projection and that append lock the row `FOR UPDATE`; don't
  add a `NOWAIT` locker beside them.
- Never read or write `is_archived`, `list_hidden` or `work_registration`:
  triggers keep the old columns in step for older replicas, and
  `agent_session_hidden_sync` must sort before `agent_session_legacy_warm_write`.
- `release_session` stops an idle actor silently, only to free memory; a stop
  anyone should see goes through `close_session`.
- `modified_at` is list recency: bump it for user-visible work, requested
  metadata changes and warm claims, never for runtime claims, recovery or
  system events.
- Wrap any new publisher of list-field changes in `SessionListRealtime`, or
  Soup lists go stale.
- The harness publishes `opened` before provisioning the sandbox; keep it there
  so the session reaches Home at once.
- The search indexing lease's `granted_at` comes from the database clock and
  versions every index write; never use a process clock.
- `ReadAgentSession` folds the full history; raw log limits break replay and
  turn numbering.
- Origin (`agent_session_source`) is descriptive: `source` and `visibility`
  decide behavior. Only `agent_trigger`'s teammate depth limit reads `depth`.
- Following a session never grants access. A non-billable session never
  claims a warm row.
- Only `name_is_generated` names are retitled; `auto_archived_at` is never
  cleared, so a session auto-archives at most once.
- Persist `AcpReady` through the fenced log before opening or restoring a
  session on an already-initialized shared runtime.
- Activity summaries read only reader-visible labels, never tool input or
  output; `disable-agent-activity-summary` is the kill switch.

## Related

- Docs: [notifications](../../docs/design/agent-session-notifications.md),
  [alerts runbook](../../docs/runbooks/agent-sessions.md) · Rules: `.agents/rules/rust/db.md`
