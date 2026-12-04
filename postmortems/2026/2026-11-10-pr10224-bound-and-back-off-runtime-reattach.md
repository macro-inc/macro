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
source: enriched
---

# fix(agent-harness): bound and back off runtime reattach

[#10224](https://github.com/macro-inc/macro/pull/10224), merged 2026-11-10.

## Symptom

An external runtime with many sessions could overload the harness on reconnect, miss WebSocket pings and repeat the reattach storm.

## Root cause

`reattach_live_sessions` eagerly restored the whole listed inventory without a shared concurrency limit or controlled retry.

## Fix

Use `service/reattach.rs` to restore active, unfinished, queued or recent sessions eagerly and attach idle ones on demand. Bound concurrent restores and retry transient failures with jittered backoff while the runtime remains connected.

## How it was found

_not recorded_

## Prevention

Add recent, idle and queued reconnect coverage in `crates/agent_harness/src/domain/service/test/reattach.rs`.

## Prior art

- [#10223](https://github.com/macro-inc/macro/pull/10223): Release hotfix carrying the same reattach change.
- [#9225](https://github.com/macro-inc/macro/pull/9225): Earlier support for reattaching native sessions after reconnect.
