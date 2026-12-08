---
pr: 13285
title: "fix(computers): retry an agent that never started on its live connection"
date: 2026-12-03
area: "computers"
crates:
  - "hosted_runtimes"
paths:
  - "crates/hosted_runtimes/src/domain/lifecycle.rs"
  - "crates/hosted_runtimes/src/domain/lifecycle/test.rs"
  - "crates/hosted_runtimes/src/domain/lifecycle/test/first_start.rs"
  - "docs/architecture/macro-computers.md"
severity: user-facing
source: enriched
---

# fix(computers): retry an agent that never started on its live connection

[#13285](https://github.com/macro-inc/macro/pull/13285), merged 2026-12-03.

## Symptom

Retrying a teammate that never came online could leave its computer stuck in Booting despite a live guest connection.

## Root cause

The retry called `boot()` and reset connection state. Its fleet restart was a no-op on the running guest, so the expected reconnect did not happen.

## Fix

The hosted runtime lifecycle keeps a connected guest Running when retrying `AgentNotStarted`. It repeats the handoff on the live connection with a fresh deadline if an agent is still awaited.

## How it was found

A development retry stayed Booting for nine minutes and hit the start deadline again.

## Prevention

`crates/hosted_runtimes/src/domain/lifecycle/test.rs` and `test/first_start.rs` cover live handoff and retry deadlines.

## Prior art

- [#11534](https://github.com/macro-inc/macro/pull/11534): Added recovery for transient computer give-up states.
