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
source: enriched
---

# fix(agent_harness): rebind a redialed session still on the evicted socket

[#11635](https://github.com/macro-inc/macro/pull/11635), merged 2026-11-20.

## Symptom

A redialed runtime could report a session restored while dropping its frames until a later prompt reconnected it.

## Root cause

Reattach treated any active actor as already attached while the displaced connection's actor was still storing its disconnected frame.

## Fix

Distinguish the actor's connection identity from the newly dialed one. Close the actor on the displaced connection before rebinding the session.

## How it was found

_not recorded_

## Prevention

Cover reconnect behavior in `crates/agent_harness/src/domain/service/test/reattach.rs`.

## Prior art

- [#9225](https://github.com/macro-inc/macro/pull/9225): added reattach after native runtime reconnects.
