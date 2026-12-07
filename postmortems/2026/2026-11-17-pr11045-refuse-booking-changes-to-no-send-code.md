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
source: enriched
---

# fix(agent-sessions): refuse booking changes to no-send code

[#11045](https://github.com/macro-inc/macro/pull/11045), merged 2026-11-17.

## Symptom

An agent run scoped to send nothing could still change bookings in ways that contacted guests or hosts.

## Root cause

The `SENDS` rules covered only one booking change route and omitted other public and authenticated booking writes.

## Fix

`agent_correlation/src/scope.rs` adds booking creation, approval, attendance, cancellation, and rescheduling mutations to `SENDS`. No-send runs block those changes.

## How it was found

_not recorded_

## Prevention

`a_run_that_sends_nothing_reaches_nobody` in `agent_correlation/src/scope/test.rs` checks the booking paths.

## Prior art

None found.
