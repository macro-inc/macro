---
pr: 11045
title: "fix(agent-sessions): refuse booking changes to no-send code"
date: 2026-11-17
area: "agent-sessions"
crates:
  - "agent_correlation"
paths:
  - "crates/agent_correlation/src/scope.rs"
  - "crates/agent_correlation/src/scope/test.rs"
severity: user-facing
source: backfilled
---

# fix(agent-sessions): refuse booking changes to no-send code

[#11045](https://github.com/macro-inc/macro/pull/11045), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

A run that sends nothing (an accepted suggestion's run) must not reach anyone else. Calendar scheduling's booking routes do, and only `POST /scheduling/bookings/{id}/change` was in `SENDS`. The others let a no-send run's code reach a booking's guest or host:
- approve, attendance and cancel;
- the public routes: book, cancel and reschedule.

## Fix

- `POST /scheduling/bookings/{id}/approve`, `/attendance` and `/cancel` join `SENDS` (`crates/agent_correlation/src/scope.rs`).
- So do `POST /scheduling/public/{profile}/{event}/book`, `/scheduling/public/bookings/{id}/cancel` and `/reschedule`.
- `a_run_that_sends_nothing_reaches_nobody` checks each of them under the calendar prefix.

Generation sessions were already refused all of these: their scope is an allowlist.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
