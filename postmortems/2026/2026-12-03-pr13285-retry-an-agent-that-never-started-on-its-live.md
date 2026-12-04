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
source: backfilled
---

# fix(computers): retry an agent that never started on its live connection

[#13285](https://github.com/macro-inc/macro/pull/13285), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

When an agent teammate never reports online, its computer gives up with `AgentNotStarted`, but the guest stays up and macrod stays connected. A retry (the team's Retry, or the operator route) then booted it: `boot()` marks it `Booting` with macrod disconnected and emits `Effect::Restart`. `Restart` is `fleet.start`, a no-op on a running guest, so the lifecycle waited for a reconnection the live macrod never makes. Only the third `MacrodMissing` restarted macrod.

On dev, a retry sat in `Booting` for nine minutes. An image upgrade meant to move the computer onto a fixed image skipped it as not running. The start deadline then failed it a second time, and that second failure released the computer and its teammate.

## Fix

- A retry of a computer that gave up with `AgentNotStarted` while macrod is connected goes straight to `Running`. If the agent is still awaited, it is handed over again on that connection with a new start deadline and redelivery timer.
- Other give-ups keep `macrod_connected` as last observed. That says nothing about the guest now (a lost guest keeps it true), so they still boot as before.
- Tests:
  - the hand-off on the live connection;
  - a live guest without an agent only clears the give-up;
  - the existing "misses its deadline after a retry is taken back" test, which now gets its deadline from the retry.
- `docs/architecture/macro-computers.md` describes the new retry.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
