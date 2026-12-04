---
pr: 7785
title: "fix(agent-egress): drop the Macro-staff gate on egress"
date: 2026-10-08
area: "agent-egress"
crates:
  - "agent_egress"
paths:
  - "crates/agent_egress/src/domain/service.rs"
  - "crates/agent_egress/src/domain/service/test.rs"
severity: user-facing
source: backfilled
---

# fix(agent-egress): drop the Macro-staff gate on egress

[#7785](https://github.com/macro-inc/macro/pull/7785), merged 2026-10-08.

## Symptom

_not recorded_

## Root cause

Every a teammate (in-process) turn for a non-staff owner dials its MCP servers (Macro, `macro_internal`, connected apps) through the egress service in-process. The staff gate refused all of them except preview, so:

- non-staff a teammate sessions got no Macro or connected-app tools at all
- failed dials aren't pooled, so every turn re-dialed every server and rmcp logged `worker quit with fatal ... the session owner is not Macro staff` once per server. That's 649 prod errors today, up from about 50–200 a day earlier in the week.

## Fix

- Remove the staff check from `EgressServiceImpl::proxy`.
- Replace the refusal tests with one asserting that an outside owner's call resolves against their own credentials and is forwarded.

## How it was found

_not recorded_

## Prevention

- `cargo test -p agent_egress`: 113 passed. Run with `SQLX_OFFLINE=true` because the local DB has drifted; these tests don't touch Postgres.
- `cargo clippy -p agent_egress -p agent_harness_service --tests` clean; `cargo fmt --check` clean.

## Prior art

_not recorded_
