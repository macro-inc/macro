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
source: backfilled
---

# fix(agent-harness): end a CAPTCHA run even when its outcome is unknown

[#12736](https://github.com/macro-inc/macro/pull/12736), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

Follow-up to #12732. An agent that sends an observed-outcome kind the harness doesn't know (a newer agent shipping before the harness, or a malformed body) got a 400 from `/brain/captcha/runs/{id}/end`. The run stayed live until expiry, which blocks the agent's next solve for up to 6 minutes.

## Fix

- `end_run` reads `observed` leniently (`solver_runs::Observed`). A known kind is stored as before. Anything else still ends the run:
  - an unknown kind, `solved` without evidence, or unknown evidence is stored as `observed_outcome = 'unknown'`, with the sent kind as `observed_evidence`. The kind is kept to ASCII letters, digits and `_`, at most 64 characters.
  - JSON it can't parse, or an oversized body, is stored as `unknown` / `unparsed`.
  - The end route no longer answers 400 or 413.
- Migration `20261201071833`: drops `agent_captcha_runs_observed_evidence_only_when_solved` and adds a check that requires evidence exactly on `solved` and `unknown`, `NOT VALID`, with `lock_timeout` 5 s. No row holds `unknown` yet, and the harness already deployed never writes it, so it meets the new check during a rolling deploy.
- The test that expected a 400 now checks that six unreadable bodies each end their run as `unknown`, with the kind they sent.
- The harness `AGENTS.md` and the CAPTCHA design doc are updated.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
