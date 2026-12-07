---
pr: 10421
title: "fix(agent-harness): forget other runtimes' queue copies on idle retire"
date: 2026-11-12
area: "agent-harness"
crates:
  - "agent_harness"
paths:
  - "crates/agent_harness/AGENTS.md"
  - "crates/agent_harness/src/domain/service/idle.rs"
  - "crates/agent_harness/src/domain/service/queue.rs"
  - "crates/agent_harness/src/domain/service/test/idle_release.rs"
severity: user-facing
source: enriched
---

# fix(agent-harness): forget other runtimes' queue copies on idle retire

[#10421](https://github.com/macro-inc/macro/pull/10421), merged 2026-11-12.

## Symptom

Agent harness memory and the hydrated-session count could retain sessions after their command workers went idle.

## Root cause

The `IdleRelease::OtherRuntime` branch retired the worker without dropping its queue copy or hydrated marker.

## Fix

Extract `forget_queue` in `agent_harness/src/domain/service/queue.rs` and call it from the other-runtime idle path as well as the existing release and delete paths. The helper clears both in-memory entries.

## How it was found

_not recorded_

## Prevention

`agent_harness/src/domain/service/test/idle_release.rs` checks that another runtime's idle session forgets and reloads its queue.

## Prior art

- [#10248](https://github.com/macro-inc/macro/pull/10248): Previously addressed per-session memory retention.
- [#10311](https://github.com/macro-inc/macro/pull/10311): Updated idle retirement when the worker holds no session.
