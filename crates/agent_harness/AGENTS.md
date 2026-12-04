# agent_harness

## What it is

Agent sessions' orchestrator: provisions sandbox containers, speaks to each
coding-agent runtime (Cursor, Codex, external macrod runtimes), routes triggers
to sessions, and relays ACP traffic between runtimes and the product.

## Start here

- `src/domain/service.rs` + `src/domain/ports.rs`: the harness service and the
  ports runtimes and container providers implement.
- `src/domain/service/queue.rs`: each session's serialized command worker.
- `src/domain/trigger_router.rs`: routes an incoming trigger to a session.
- `src/outbound/runtime_registry.rs`: live runtime connections, dials, reattach.
- `src/outbound/agent_prompt_composer.rs`: builds `<m-agent-context>`.
- `src/inbound/runtime_gateway.rs`: the runtime dial endpoint.

## Scope

- Owns: session lifecycle orchestration, container provisioning, runtime
  selection, reattach, idle release, the teammates' fan-out cap, external chat
  replies, MCP and tool-approval wiring for sandboxed sessions.
- Not here: session state → `crates/agent_session`; egress credentials →
  `crates/agent_egress`; the ACP wire protocol → `crates/agent_runtime_protocol`.

## Boundaries

- Depends on: `agent_session`, `agent_egress`, `agent_runtime_protocol`,
  `agent_trigger`, `ai_billing`, `jev`, `connectors`.
- Used by: `services/agent_harness_service`, its only host.

## Recipes

- Add a runtime: `src/domain/<runtime>.rs` → `src/outbound/<runtime>.rs` →
  `src/domain/service.rs` → `src/inbound/capability_discovery.rs` if needed.
- Add a trigger source: `crates/agent_trigger` → `src/domain/trigger_router.rs`
  → `src/inbound/kafka.rs`.
- Changed `container/` or the sidecar: `just rebuild-daytona` or
  `just build-local --force`; other recipes silently reuse a stale image.

## Checks

- `cargo nextest run -p agent_harness --lib --test-threads=2` (`SQLX_OFFLINE`
  unset); run the database-backed suite with process isolation, as CI does.

## Gotchas

- A session's commands run one at a time on its worker: keep deduplication and
  state changes there, not in callers.
- `src/outbound/egress.rs` lists MCP servers only through
  `connectors::McpConnectionsService`; never filter by source, flag or `enabled`.
- Never record a session token: spans carry only whether one was presented and
  matched.
- An external runtime's prompt is authorized when accepted and again at
  dispatch (`runtime_refusal`), so a prompt queued before access was removed
  never runs.
- Only directly authenticated users with edit access answer ACP permissions;
  programs (`macro_authorization::is_program_run`) may deny but never approve.
- The fan-out cap (`src/domain/fanout.rs`) holds only action-caused chains rooted
  at an agent teammate. The slot store is required: until the host calls
  `with_fanout`, a session that might be held fails to dispatch.
- Idle release of an in-process session uses `release_session`, never
  `close_session`: no disconnect frame, lifecycle event or webhook.
- A new message to runtimes goes only to those that list it in the
  `x-macro-runtime-accepts` dial header (`RuntimeAccepts`); older ones never see it.
- Every `<m-agent-context>` states `<you>` (the bot) and `<current_time>` in the
  sender's zone; models have no other source, so no composition path drops them.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/rust/security.md`
- Docs: [runtimes runbook](../../docs/runbooks/agent-harness-runtimes.md)
  (presence, reattach and fan-out debugging),
  [sessions runbook](../../docs/runbooks/agent-sessions.md)
