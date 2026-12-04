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
source: backfilled
---

# fix(agent_harness): close a connection a late lease renewal restored

[#11539](https://github.com/macro-inc/macro/pull/11539), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

A presence lease renewal lists the registry's connections, then upserts their `harness_runtime_connection` rows. A connection that closes in between has its row deleted by the close and then re-inserted by the renewal, because the renewal is an upsert. The harness then reads connected for up to the 30 s lease after macrod is gone. On a Macro computer, `ComputerPresence::disconnected` re-reads presence after its delete, sees the restored row, decides the computer is still connected, and never sends `MacrodDisconnected` to the computer lifecycle.

The first commit reproduces this on current main: two registry tests over a fake presence that upserts like Postgres fail there, and a SQL test shows the restored row reads connected under the computer presence lock.

## Fix

- `HarnessPresence::renew` returns the connections whose rows it had to insert again (`PgHarnessPresence` already computed this as `xmax = 0`; `ComputerPresence` passes it through).
- `RuntimeRegistry::renew_presence` closes again, through the existing `disconnected` chain, any restored connection the registry no longer holds. A close leaves the registry before it deletes its row, so either the renewal sees it gone or the close's delete runs after the renewal's write. The undo is spawned so a slow close (computer presence lock, lifecycle calls) can't delay the next renewal past the lease. It logs `harness_runtime_lease_restore_undone`.
- Unchanged: a restore of a connection the registry still holds (attach write failed or row reaped) is kept, and a redial gets a new connection id, so it is never touched.
- Each renewal is one trace: `harness.registry.renew` (`connections`, `restored`, `undone`) around the adapter's `harness.presence.renew` (`replica`, `renewed`, `restored`, `error`), with each undo's `harness.presence.disconnected` under it.
- No migration; the renew SQL is unchanged.
- `crates/agent_harness/AGENTS.md` documents the undo and its event.


Macro: MACRO-5063

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
