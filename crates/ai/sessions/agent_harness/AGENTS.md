# agent_harness

Agent sessions' orchestrator: sandbox containers, coding-agent runtimes, trigger
routing and ACP relay. Session state → `crates/ai/sessions/agent_session`; egress
credentials → `crates/ai/teammates/agent_egress`; ACP wire protocol →
`crates/ai/sessions/agent_runtime_protocol`. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Recipes

- Changed `container/` or the sidecar: `just rebuild-daytona` or
  `just build-local --force`; other recipes silently reuse a stale image.

## Checks

- `cargo nextest run -p agent_harness_core -p agent_harness_inbound -p agent_harness_outbound --lib --test-threads=2` (`SQLX_OFFLINE`
  unset); run the database-backed suite with process isolation, as CI does.

## Gotchas

- A session's commands run one at a time on its worker
  (`core/src/service/queue.rs`): keep deduplication and state changes there.
  The worker's lifecycle is a pure machine (`core/src/service/worker.rs`,
  tested in `worker/test.rs` with no tokio), the role model for the
  `pattern-pure-machine` skill; `run_session_worker` is the shell that
  carries out its effects.
- `outbound/src/egress.rs` lists MCP servers only through
  `connectors::McpConnectionsService`; never filter by source, flag or `enabled`.
- Never record a session token: spans carry only whether one was presented and
  matched.
- An external runtime's prompt is authorized when accepted and again at
  dispatch (`runtime_refusal`), so a prompt queued before access was removed
  never runs.
- Only directly authenticated users with edit access answer ACP permissions;
  programs (`macro_authorization::is_program_run`) may deny but never approve.
- The fan-out cap (`core/src/fanout.rs`) holds only action-caused chains
  rooted at an agent teammate. Until the host calls `with_fanout`, a session
  that might be held fails to dispatch.
- Idle release of an in-process session uses `release_session`, never
  `close_session`: no disconnect frame, lifecycle event or webhook.
- A new message to runtimes goes only to those that list it in the
  `x-macro-runtime-accepts` dial header (`RuntimeAccepts`).
- Owner-caused wakes (`domain/owner_wakes.rs`: `app.connected`, `review.decided`,
  `review.settled`, `import.planned`) run as `Program` for the owner only when
  tracing cleanly through `ReviewOrigins`/`recorded_turns` with no intervening
  other-actor turn.
- Every `<m-agent-context>` states `<you>` (the bot) and `<current_time>` in the
  sender's zone; models have no other source, so no composition path drops them.

## Related

- [Runtimes runbook](../../../../docs/runbooks/agent-harness-runtimes.md) (presence,
  reattach, fan-out), [sessions runbook](../../../../docs/runbooks/agent-sessions.md)
