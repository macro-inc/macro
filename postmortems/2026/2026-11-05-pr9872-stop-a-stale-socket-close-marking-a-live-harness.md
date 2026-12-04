---
pr: 9872
title: "fix(harnesses): stop a stale socket close marking a live harness offline"
date: 2026-11-05
area: "harnesses"
crates:
  - "agent_harness"
  - "agent_harness_service"
  - "coding_agent_worker"
  - "harnesses"
  - "macro_db_client"
paths:
  - ".sqlx/query-1c08845abe8781e7beb18b8dbf5e367cf3b95acc7a26029a553efd8e2ca2b7a9.json"
  - ".sqlx/query-65324cc6bff4a47702524a0ffc2b2e12acbd283bb0e90732e64cb74ad430ebcb.json"
  - ".sqlx/query-65ad06326d16861dbcce0f6d6c0a6e3459cb21197ed70222a139bbfc727e9c0d.json"
  - ".sqlx/query-88f86058dc56cda26b0c2be64b6b2e183027fc2dae082a901caa6c40c1d89d93.json"
  - ".sqlx/query-b4d134196b124c4c4a6b0ca5ceb6c8b0c14fbe1d11ad9c260c9108a27f64134d.json"
  - ".sqlx/query-c5052e4731eb9c665326a8884c1776feefaf57d261a5fe18c4a885feb4ffeed0.json"
  - ".sqlx/query-de149836f561243b3afb7c1b1b8f74e79f1a89a7097a81754ceb38ba85008990.json"
  - ".sqlx/query-e40e811009a56836ce10a1cd8d731a74aaaf7f7ddda8ff82abb89d6c10fc8524.json"
  - ".sqlx/query-f1bfc93ff556e8fc22dbc7788dc5474aa042c379d0f255faa0b487c5480bffcb.json"
  - "crates/agent_harness/AGENTS.md"
  - "crates/agent_harness/src/domain/ports.rs"
  - "crates/agent_harness/src/outbound/runtime_registry.rs"
  - "crates/agent_harness/src/outbound/runtime_registry/test.rs"
  - "crates/coding_agent_worker/AGENTS.md"
  - "crates/coding_agent_worker/src/daemon.rs"
  - "crates/coding_agent_worker/src/daemon/test.rs"
  - "crates/coding_agent_worker/src/outbound/stream.rs"
  - "crates/coding_agent_worker/src/outbound/stream/test.rs"
  - "crates/coding_agent_worker/src/runtime.rs"
  - "crates/coding_agent_worker/src/tui/api.rs"
  - "crates/coding_agent_worker/src/tui/app.rs"
  - "crates/coding_agent_worker/src/tui/ui/shell.rs"
  - "crates/harnesses/AGENTS.md"
  - "crates/harnesses/src/domain/models.rs"
  - "crates/harnesses/src/inbound/axum_router.rs"
  - "crates/harnesses/src/inbound/axum_router/test.rs"
  - "crates/harnesses/src/outbound/pg_harness_repo.rs"
  - "crates/harnesses/src/outbound/pg_harness_repo/tests.rs"
  - "crates/macro_db_client/migrations/20261105153310_create_harness_runtime_connections.sql"
  - "infra/stacks/monitoring/AGENTS.md"
  - "infra/stacks/monitoring/README.md"
  - "infra/stacks/monitoring/index.ts"
  - "infra/stacks/monitoring/monitors/harness-presence.ts"
  - "services/agent_harness_service/src/harness_bindings.rs"
  - "services/agent_harness_service/src/harness_bindings/test.rs"
  - "services/agent_harness_service/src/main.rs"
severity: user-facing
source: backfilled
---

# fix(harnesses): stop a stale socket close marking a live harness offline

[#9872](https://github.com/macro-inc/macro/pull/9872), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

Harnesses read as offline for hours while macrod held a healthy runtime connection. The app then flags their agents as offline in mentions and reports them as unavailable coding agents.

`connected` was `last_connected_at > last_disconnected_at`, and each close was guarded only inside its own replica. When a runtime redials onto another replica, the first replica has no way to know. It stamps the disconnect whenever it notices the old socket, that stamp is newer than the connect, and the harness reads offline until its next reconnect.

In one production case a replica's runtime stalled for about 28 seconds. A daemon gave up on the silent socket and redialed the other replica. The stalled replica then woke 4.6 seconds after that connect and dropped its 50 connections, including the old one. That harness read offline for 4h23m while the new connection stayed attached.

Production logs from a recent 3.5 day window show 249 such closes, on 54 to 58 harnesses per day at the peak. 125 of them lasted over five minutes, the longest about 16.7 hours, for roughly 590 harness-hours of false offline in total. These figures are derived from log ordering.

Replica crashes had the opposite bug: they write no disconnect, so the harness read as connected indefinitely.

## Fix

```
before: one pair of timestamps per harness, last writer wins

  A: connect(old)  ............................ A: disconnect  -> offline
  B:                  connect(new, still live)

after: one leased row per connection

  A: insert old .............................. A: delete old
  B:             insert new, renew every 10s ................... -> connected
```

A harness is connected while a row with an unexpired lease exists. A close removes only its own row, so the order replicas notice closes in stops mattering. Each replica renews the leases of what it holds, so a crash reads offline within 30 seconds without any write.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/harnesses/src/outbound/pg_harness_repo/tests.rs`

## Prior art

_not recorded_
