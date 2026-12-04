---
pr: 10224
title: "fix(agent-harness): bound and back off runtime reattach"
date: 2026-11-10
area: "agent-harness"
crates:
  - "agent_harness"
  - "agent_session"
  - "coding_agent_worker"
  - "macro_db_client"
paths:
  - ".sqlx/query-07c679c87451a67f218808b846061fa7e225ba31c9d99eed215f28802fb39a08.json"
  - ".sqlx/query-265245f95b854dbac23d906259e3e8fb35df38a08bdf76f51d610732cf4cda10.json"
  - ".sqlx/query-748bce7138e61fdc5840510f1b46c6f043da8f4cb23ffefaf61a46899d2a3a85.json"
  - ".sqlx/query-92f23b9a8045db4366b5f67b6ad7f0991c56f0aecb73047b5dd6bfc852181ac4.json"
  - ".sqlx/query-dc1bc098ba81938c7ef4a9cd2146b69df65115072fa49d07c2c6e7b4b7a226a6.json"
  - "Cargo.lock"
  - "crates/agent_harness/AGENTS.md"
  - "crates/agent_harness/Cargo.toml"
  - "crates/agent_harness/src/domain/service.rs"
  - "crates/agent_harness/src/domain/service/deliver.rs"
  - "crates/agent_harness/src/domain/service/queue.rs"
  - "crates/agent_harness/src/domain/service/reattach.rs"
  - "crates/agent_harness/src/domain/service/test/reattach.rs"
  - "crates/agent_harness/src/outbound/cursor/manager/test.rs"
  - "crates/agent_harness/src/outbound/routing/test.rs"
  - "crates/agent_harness/src/outbound/runtime_registry.rs"
  - "crates/agent_harness/src/outbound/runtime_registry/test.rs"
  - "crates/agent_harness/src/testing/helpers/agent.rs"
  - "crates/agent_session/src/domain/connection.rs"
  - "crates/agent_session/src/domain/connection/test.rs"
  - "crates/agent_session/src/domain/ports.rs"
  - "crates/agent_session/src/domain/service.rs"
  - "crates/agent_session/src/domain/service/test.rs"
  - "crates/agent_session/src/domain/session/actors.rs"
  - "crates/agent_session/src/outbound/postgres.rs"
  - "crates/agent_session/src/outbound/postgres/recovery.rs"
  - "crates/agent_session/src/outbound/postgres/test/list_activity.rs"
  - "crates/agent_session/src/testing.rs"
  - "crates/coding_agent_worker/README.md"
  - "crates/coding_agent_worker/src/herdr/acp_agent.rs"
  - "crates/coding_agent_worker/src/herdr/acp_agent/test.rs"
  - "crates/macro_db_client/migrations/20261110150952_agent_session_turn_interrupted.sql"
severity: user-facing
source: backfilled
---

# fix(agent-harness): bound and back off runtime reattach

[#10224](https://github.com/macro-inc/macro/pull/10224), merged 2026-11-10.

## Symptom

_not recorded_

## Root cause

On every dial, an external runtime that lists hundreds of sessions had all of them reattached at once. Each one claimed its session, provisioned egress and restored over ACP. That starved the replica until the runtime's WebSocket pings timed out and it redialed, which started the whole batch again.

The hotfix PR #10223 carries the same commit, cut from the release currently deployed.

## Fix

- A dial restores a listed session only when it has a command in flight, a durable queue, or user-visible activity (`modified_at`) in the last hour. Idle sessions bind on their next prompt or delivery, through the existing reconnect path. Durable notifications and conversation recovery keep reaching their sessions through their own sweeps.
- At most `REATTACH_CONCURRENCY` (8) attaches run at once. A failed attach is retried up to 3 times with jittered exponential backoff, and only while the runtime stays connected.
- The `agent.runtime.reattach` span records `reattach_eager`, `reattach_lazy`, `reattach_skipped` and `reattach_failures`.
- Test: a redial restores a recent session and leaves an idle one for its next prompt. The existing queued-prompt test now backdates its session, so it covers the idle-but-queued case.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
