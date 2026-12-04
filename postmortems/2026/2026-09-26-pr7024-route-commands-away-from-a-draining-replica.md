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
source: backfilled
---

# fix(agent_harness): route commands away from a draining replica

[#7024](https://github.com/macro-inc/macro/pull/7024), merged 2026-09-26.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

- `a_draining_holder_stops_managing_and_can_be_taken_over`
- `draining_is_idempotent_and_needs_no_prior_heartbeat`
- `a_draining_replica_stops_managing_its_sessions`
- `a_draining_replica_starts_no_new_work`

`cargo check -p agent_session --offline --lib` passed here. `agent_harness` did not link in this environment (`rdkafka` needs `libstdc++`, which the image linker cannot find). Package tests were not run.


<div><a href="https://cursor.com/agents/bc-c478fb23-0392-469c-8ed9-c2c2b74df39b?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-c478fb23-0392-469c-8ed9-c2c2b74df39b&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
