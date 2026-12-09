---
pr: 11539
title: "fix(agent_harness): close a connection a late lease renewal restored"
date: 2026-11-20
area: "agent_harness"
crates:
  - "agent_harness"
  - "agent_harness_service"
paths:
  - "crates/agent_harness/AGENTS.md"
  - "crates/agent_harness/src/domain/ports.rs"
  - "crates/agent_harness/src/outbound/runtime_registry.rs"
  - "crates/agent_harness/src/outbound/runtime_registry/test.rs"
  - "services/agent_harness_service/src/computers.rs"
  - "services/agent_harness_service/src/computers/presence/test.rs"
  - "services/agent_harness_service/src/harness_bindings.rs"
  - "services/agent_harness_service/src/harness_bindings/test.rs"
severity: user-facing
source: enriched
---

# fix(agent_harness): close a connection a late lease renewal restored

[#11539](https://github.com/macro-inc/macro/pull/11539), merged 2026-11-20.

## Symptom

A closed macrod connection could appear live until its lease expired. On a hosted
computer the stale row could also suppress the lifecycle disconnect event.

## Root cause

Presence renewal took a registry snapshot and upserted its rows. A close between those
steps deleted the row, then the upsert recreated it.

## Fix

`crates/agent_harness/src/domain/ports.rs` returns the connections restored by renewal.
`outbound/runtime_registry.rs` checks them against the live registry and invokes normal
disconnect cleanup asynchronously for a missing connection.

## How it was found

Registry regression tests reproduced the renewal race, and a SQL test showed that the
restored row counted as connected under the computer presence lock.

## Prevention

`crates/agent_harness/src/outbound/runtime_registry/test.rs` covers renewal racing with
disconnect. `services/agent_harness_service/src/computers/presence/test.rs` and
`src/harness_bindings/test.rs` cover presence behavior.

## Prior art

- [#9872](https://github.com/macro-inc/macro/pull/9872): Handles a related close and presence ordering race.
