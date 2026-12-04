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
source: enriched
---

# fix(agent-harness): stop memory growing with every session touched

[#10248](https://github.com/macro-inc/macro/pull/10248), merged 2026-11-11.

## Symptom

Agent harness memory grew with every session touched and stayed allocated until process replacement.

## Root cause

In-memory conversation and tool state, session actors, and command workers had no idle release path.

## Fix

`agent_harness/src/domain/service/idle.rs` adds idle release of session resources. The harness and `InMemAgentManager` coordinate command workers and runtime state so inactive sessions can be reclaimed.

## How it was found

Resident memory measurements rose with distinct session activity over multiple days.

## Prevention

`service/test/idle_release.rs`, `service/test/command_workers.rs`, and `agent_inmem/src/outbound/manager/test.rs` cover release and worker lifecycle.

## Prior art

None found.
