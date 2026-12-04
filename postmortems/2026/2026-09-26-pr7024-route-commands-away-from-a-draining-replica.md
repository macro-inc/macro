---
pr: 7024
title: "fix(agent_harness): route commands away from a draining replica"
date: 2026-09-26
area: "agent_harness"
crates:
  - "agent_harness"
  - "agent_harness_service"
  - "agent_session"
  - "macro_db_client"
paths:
  - ".sqlx/query-261d5942ee454cde346794b4359e074c02c9336dc7c986b2580adf55fdf16e52.json"
  - ".sqlx/query-6a7c20eb5577db0bf0d2e48a979287b681a881ffc25a6151b227c6f7f0b493fd.json"
  - ".sqlx/query-d14d902edcd7cc7f630777c955c874cf78cd17eadd87b0576fc74c3eaa334f78.json"
  - ".sqlx/query-fb950b8781c622a0a2ab6e1ecfcad83128686484103d19cb273cffcb08b50a07.json"
  - "crates/agent_harness/src/domain/service/queue.rs"
  - "crates/agent_harness/src/domain/service/test.rs"
  - "crates/agent_session/src/domain/error.rs"
  - "crates/agent_session/src/domain/model.rs"
  - "crates/agent_session/src/domain/ports.rs"
  - "crates/agent_session/src/domain/service.rs"
  - "crates/agent_session/src/domain/service/test.rs"
  - "crates/agent_session/src/inbound/axum_router.rs"
  - "crates/agent_session/src/outbound/postgres.rs"
  - "crates/agent_session/src/outbound/postgres/test.rs"
  - "crates/agent_session/src/testing.rs"
  - "crates/macro_db_client/migrations/20260925222628_harness_replica_draining.sql"
  - "services/agent_harness_service/src/main.rs"
severity: user-facing
source: enriched
---

# fix(agent_harness): route commands away from a draining replica

[#7024](https://github.com/macro-inc/macro/pull/7024), merged 2026-09-26.

## Symptom

During a rolling deploy, a harness could accept an agent prompt with HTTP 200 and lose it when the draining replica exited.

## Root cause

Session lease routing considered heartbeat freshness alone, so a draining replica remained eligible as long as it kept heartbeating.

## Fix

The shutdown path records `draining_at`, and `lease_view` reads holder and caller drain state together. `queue.rs` refuses new work on the draining replica with a retryable response. A serving replica can claim the session with an updated fence.

## How it was found

_not recorded_

## Prevention

`crates/agent_harness/src/domain/service/test.rs` checks refused prompts and opens during drain. `crates/agent_session/src/domain/service/test.rs` and `outbound/postgres/test.rs` cover lease routing and persistence.

## Prior art

- [#6743](https://github.com/macro-inc/macro/pull/6743): Earlier version of the draining replica routing change.
- [#6960](https://github.com/macro-inc/macro/pull/6960): Made waiting prompts durable so a successor can restore the queue.
