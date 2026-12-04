---
pr: 10248
title: "fix(agent-harness): stop memory growing with every session touched"
date: 2026-11-11
area: "agent-harness"
crates:
  - "agent_harness"
  - "agent_harness_service"
  - "agent_inmem"
  - "agent_session"
  - "macro_entrypoint"
  - "mcp_toolset"
paths:
  - "Cargo.lock"
  - "crates/agent_harness/AGENTS.md"
  - "crates/agent_harness/src/domain/ports.rs"
  - "crates/agent_harness/src/domain/service.rs"
  - "crates/agent_harness/src/domain/service/idle.rs"
  - "crates/agent_harness/src/domain/service/queue.rs"
  - "crates/agent_harness/src/domain/service/test.rs"
  - "crates/agent_harness/src/domain/service/test/command_workers.rs"
  - "crates/agent_harness/src/domain/service/test/idle_release.rs"
  - "crates/agent_harness/src/outbound/routing.rs"
  - "crates/agent_harness/src/outbound/routing/test.rs"
  - "crates/agent_harness/src/testing/helpers/containers.rs"
  - "crates/agent_inmem/AGENTS.md"
  - "crates/agent_inmem/src/domain/agent.rs"
  - "crates/agent_inmem/src/domain/replay.rs"
  - "crates/agent_inmem/src/domain/replay/test.rs"
  - "crates/agent_inmem/src/domain/session.rs"
  - "crates/agent_inmem/src/outbound/manager.rs"
  - "crates/agent_inmem/src/outbound/manager/test.rs"
  - "crates/agent_session/AGENTS.md"
  - "crates/agent_session/src/domain/model.rs"
  - "crates/agent_session/src/domain/service.rs"
  - "crates/agent_session/src/domain/session/actors.rs"
  - "crates/agent_session/src/domain/session/session.rs"
  - "crates/agent_session/src/domain/session/types.rs"
  - "crates/macro_entrypoint/AGENTS.md"
  - "crates/macro_entrypoint/Cargo.toml"
  - "crates/macro_entrypoint/src/lib.rs"
  - "crates/macro_entrypoint/src/test.rs"
  - "crates/mcp_toolset/AGENTS.md"
  - "crates/mcp_toolset/src/lib.rs"
  - "crates/mcp_toolset/src/mangle.rs"
  - "services/agent_harness_service/AGENTS.md"
  - "services/agent_harness_service/Cargo.toml"
  - "services/agent_harness_service/src/config.rs"
  - "services/agent_harness_service/src/config/test.rs"
  - "services/agent_harness_service/src/containers.rs"
  - "services/agent_harness_service/src/containers/test.rs"
  - "services/agent_harness_service/src/main.rs"
  - "services/agent_harness_service/src/runtime_gauges.rs"
severity: user-facing
source: backfilled
---

# fix(agent-harness): stop memory growing with every session touched

[#10248](https://github.com/macro-inc/macro/pull/10248), merged 2026-11-11.

## Symptom

_not recorded_

## Root cause

agent-harness-service's resident memory grows from boot until the task is
replaced and is never reclaimed. Over the 52 hours to 2026-11-10 both prod
tasks went from 1.2 GB to 5.7-6.0 GB of their 8 GiB limit (87-92 MB/h); growth
tracks activity, not time. At least 4,466 distinct sessions were active in that
window, about 2 MB per session touched. Deploys every 1-3 days are the only
reason nothing has been killed for memory yet.

The process never released per-session state. These stayed until the session
was deleted or the process restarted:

- for in-process sessions: the conversation (`InMemAgentManager` `store`), the
  agent task with its MCP tool schemas (`live`) and the egress token
  (`tokens`);
- the session's `agent_session` actor, which holds a fold of its entire log;
- the harness's command worker: a task and an unbounded channel per session,
  never exiting, not even after delete. Notification recovery creates one
  for every pending session, including sessions another replica manages.

glibc malloc adds fragmentation on top.

## Fix

An idle release is internal to the process: it writes nothing to the
session's log, publishes nothing, sends no lifecycle event (so no
`agent_session.stopped` webhook or SSE event, no tool-approval release) and
changes no session state (`status`, `turn_state`, `modified_at`).

```
command worker (one per session, commands serialized)
  recv ── command ──► run it ──► loop
  │
  └─ 15 min with no command (WORKER_IDLE_TIMEOUT)
       release_idle (idle.rs), still on the worker, so commands queue behind it:
         1 quiet?     nothing admitted and unresolved in `busy` (a running turn,
                      held tool call, open question), local queue empty, no
                      notification batch bound                    ── no ─► keep all
         2 lossless?  (skipped for a copy left behind: no actor here and a peer
                      manages the session)
                      ContainerManager::idle_release_is_lossless: the in-process
                      manager rebuilds the state from the log, as the next
                      attach would, and compares it with the live one ── no ─► keep all
         3 in-process actor attached here?
             AgentSessionService::release_session (silent, not close_session):
               actor refuses (Busy) unless its machine is live with no turn,
               permission request, elicitation or queued action ── busy ─► keep all
               else: flush buffered frames (bounded by the delivery
                     timeout), stop with CloseReason::Released:
                 no `disconnected` frame, no telemetry close, no
                 session_stopped callback (so no SessionStopped command and no
                 Stopped event); claim released under its own fence
         4 ContainerManager::release_idle: drop the in-process conversation,
           agent task and egress token (and its pooled MCP sessions)
         5 forget the queue working copy and `hydrated` mark
       retire_worker: remove_if(entry is this channel AND channel empty)
         removed ─► worker exits;  not ─► a command arrived: run it

next command
  send_to_worker ─► no entry: new worker
  deliver ─► send_action ─► Disconnected (no actor here) ─► reconnect():
    containers.resume ─► attach: rebuild from the log, mint and store a new token
    attach_session    ─► new actor; fold catches up on the log
    restore_queue     ─► durable queue reloaded

_Truncated; see [the PR](https://github.com/macro-inc/macro/pull/10248)._

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
