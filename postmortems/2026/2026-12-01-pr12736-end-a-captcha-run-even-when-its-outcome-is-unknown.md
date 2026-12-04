---
pr: 12736
title: "fix(agent-harness): end a CAPTCHA run even when its outcome is unknown"
date: 2026-12-01
area: "agent-harness"
crates:
  - "agent_harness_service"
  - "macro_db_client"
paths:
  - "crates/macro_db_client/migrations/20261201071833_agent_captcha_run_unknown_observed_outcome.sql"
  - "docs/design/agent-teammates-captcha.md"
  - "services/agent_harness_service/AGENTS.md"
  - "services/agent_harness_service/src/captcha_gateway.rs"
  - "services/agent_harness_service/src/captcha_gateway/test.rs"
  - "services/agent_harness_service/src/solver_runs.rs"
  - "services/agent_harness_service/src/solver_runs/pg.rs"
severity: user-facing
source: enriched
---

# fix(agent-harness): end a CAPTCHA run even when its outcome is unknown

[#12736](https://github.com/macro-inc/macro/pull/12736), merged 2026-12-01.

## Symptom

A CAPTCHA run could remain open until expiry after its end request contained an unknown outcome.

## Root cause

The end handler rejected unrecognized or unreadable outcome payloads before closing the run.

## Fix

`captcha_gateway.rs` and `solver_runs.rs` close the run and record an unknown outcome when they cannot interpret the payload. The migration permits the corresponding evidence for unknown outcomes.

## How it was found

_not recorded_

## Prevention

`services/agent_harness_service/src/captcha_gateway/test.rs` checks that unreadable outcomes still end the run.

## Prior art

- [#12732](https://github.com/macro-inc/macro/pull/12732): Earlier change to run outcome handling.
