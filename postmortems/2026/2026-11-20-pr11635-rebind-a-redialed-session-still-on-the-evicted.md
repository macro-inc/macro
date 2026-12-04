---
pr: 11635
title: "fix(agent_harness): rebind a redialed session still on the evicted socket"
date: 2026-11-20
area: "agent_harness"
crates:
  - "agent_harness"
  - "agent_harness_service"
  - "agent_session"
paths:
  - "crates/agent_harness/AGENTS.md"
  - "crates/agent_harness/src/domain/ports.rs"
  - "crates/agent_harness/src/domain/service/deliver.rs"
  - "crates/agent_harness/src/domain/service/test/reattach.rs"
  - "crates/agent_harness/src/outbound/runtime_registry.rs"
  - "crates/agent_session/src/domain/connection.rs"
  - "crates/agent_session/src/domain/service.rs"
  - "crates/agent_session/src/testing.rs"
  - "services/agent_harness_service/src/computers/wake.rs"
  - "services/agent_harness_service/src/computers/wake/test.rs"
severity: user-facing
source: backfilled
---

# fix(agent_harness): rebind a redialed session still on the evicted socket

[#11635](https://github.com/macro-inc/macro/pull/11635), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

Macro: MACRO-5108 (https://macro.com/app/task/01a1c726-0d39-752b-88c5-e98aa974be58)

When an external runtime redials, the registry evicts the old connection
at once, but each session actor on it leaves `active` only after it has
stored its `disconnected` frame (bounded by the actor's 60 s write
timeout). `reattach` treated "in `active` with commands" as attached, so a
dial landing in that window reported the session restored without
binding it to the new socket. The new connection then dropped the
session's frames as belonging to a session that had gone, until its next
prompt reconnected it.

## Fix

```
redial ──► registry: insert B, evict A ──► A's actors: write `disconnected` … leave
   │
   └─► reattach(session)
         attached here?  no ─────────────────────────► reconnect (bind on B)
                         yes, on B (current) ────────► keep actor
                         yes, on A (displaced) ──► close_session (wait for A's actor)
                                                    └► reconnect (bind on B)
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
