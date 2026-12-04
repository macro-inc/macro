---
pr: 9225
title: "fix(macrod): reattach native sessions after macrod reconnects"
date: 2026-11-03
area: "macrod"
crates:
  - "agent_harness"
  - "agent_harness_service"
  - "agent_session"
  - "coding_agent_worker"
paths:
  - ".sqlx/query-03c32e58e85365fdb5339194dc3c24a2fdc0c8dc6b0a4b7574e024db739193ed.json"
  - "crates/agent_harness/AGENTS.md"
  - "crates/agent_harness/src/domain/model.rs"
  - "crates/agent_harness/src/domain/ports.rs"
  - "crates/agent_harness/src/domain/service.rs"
  - "crates/agent_harness/src/domain/service/deliver.rs"
  - "crates/agent_harness/src/domain/service/queue.rs"
  - "crates/agent_harness/src/domain/service/test.rs"
  - "crates/agent_harness/src/domain/service/test/reattach.rs"
  - "crates/agent_harness/src/inbound/runtime_gateway.rs"
  - "crates/agent_harness/src/outbound/runtime_registry.rs"
  - "crates/agent_harness/src/outbound/runtime_registry/test.rs"
  - "crates/agent_harness/src/testing/helpers/agent.rs"
  - "crates/agent_session/src/domain/connection.rs"
  - "crates/agent_session/src/domain/connection/test.rs"
  - "crates/agent_session/src/domain/session/mod.rs"
  - "crates/agent_session/src/domain/session/session.rs"
  - "crates/agent_session/src/domain/session/types.rs"
  - "crates/coding_agent_worker/README.md"
  - "crates/coding_agent_worker/src/herdr/acp_agent.rs"
  - "crates/coding_agent_worker/src/herdr/acp_agent/fixtures/live_herdr.sh"
  - "crates/coding_agent_worker/src/herdr/acp_agent/test.rs"
  - "crates/coding_agent_worker/src/herdr/store.rs"
  - "crates/coding_agent_worker/src/herdr/store/test.rs"
  - "services/agent_harness_service/Cargo.toml"
  - "services/agent_harness_service/src/harness_bindings.rs"
  - "services/agent_harness_service/src/harness_bindings/test.rs"
  - "services/agent_harness_service/src/main.rs"
severity: user-facing
source: backfilled
---

# fix(macrod): reattach native sessions after macrod reconnects

[#9225](https://github.com/macro-inc/macro/pull/9225), merged 2026-11-03.

## Symptom

_not recorded_

## Root cause

Native Herdr sessions stopped syncing to Macro after macrod restarted or its runtime gateway reconnected. Each new connection spawns a fresh `macrod herdr-acp`, whose transcript observers start only on `session/new` or `session/load`. The harness binds sessions lazily, so nothing loaded them again until someone sent a control from Macro. Work done directly in Herdr kept running but never reached Macro.

## Fix

Reconnection uses native ACP: `initialize`, then `session/list`, then the existing load path.

- **Connection** (`agent_session`):
  - `RuntimeConnection::list_sessions()` waits for the runtime to report ready, then runs the connection's one `initialize`. It publishes the result through the handshake every session shares, so sessions that bind later reuse it and don't initialize again. If a session already claimed the handshake, it waits for that session's result instead.
  - When the agent advertises `sessionCapabilities.list`, it pages through `session/list`. An agent without the capability lists nothing.
  - If the caller gives up while `initialize` is still in flight, the handshake goes back to a waiting session, so no session is stuck behind it.
  - Answers to the connection's own requests are routed to the connection, never into a session transcript.
- **Harness** (`agent_harness`):
  - `RuntimeRegistry` lists the sessions on each new dial, with a 30 s deadline.
  - `AgentHarnessService::reattach_live_sessions` resolves them to sessions whose bot is bound to *that* harness now. That scoping is the authorization.
  - For each one it runs an internal `HarnessCommand::Reattach` on the session's own command worker. `Reattach` restores the transport through the existing `reconnect` path (`session/load` or `session/resume`) without prompting. It skips sessions that are already attached, archived or managed, so repeated reports and retries are no-ops, and one failing session never stops the others.
  - Spans: `agent.runtime.live_sessions` → `agent.runtime.reattach` (follows-from) → per-session `reattach`.
- **Service**: adds `PgHarnessBindings::sessions_on_harness` (scoped by `agent_configs.harness_id`, ignoring deleted harnesses), wires the registry → harness channel in `main.rs`, and adds the `.sqlx` entry.
- **macrod** (`coding_agent_worker`):
  - `herdr-acp` advertises `sessionCapabilities.list` and answers `session/list`, optionally filtered by `cwd`. The answer holds the stored sessions of its agent kind whose Herdr agent still runs.
  - Only an explicit `agent_not_found` means an agent is closed. Other lookup failures are retried up to three times. Agents closed in Herdr are never reopened.
  - The following `session/load` replays history Macro missed, once and in order, and restarts the observer that forwards later local turns and their completion.

Model, permissions and a running native turn are untouched: the reattach is the same load a Macro control already triggers, and it never prompts.

Macro tasks:
- MACRO-4274

https://macro.com/app/task/01a18439-b56d-7def-a838-70bb13e80a80

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
