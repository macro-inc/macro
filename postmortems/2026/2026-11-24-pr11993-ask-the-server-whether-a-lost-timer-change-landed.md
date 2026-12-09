---
pr: 11993
title: "fix(time-tracking): ask the server whether a lost timer change landed"
date: 2026-11-24
area: "time-tracking"
crates:
  - "web"
paths:
  - "apps/web/src/features/time-tracking/primitives/running-timer.test.ts"
  - "apps/web/src/features/time-tracking/primitives/running-timer.ts"
  - "apps/web/src/features/time-tracking/queries/timer.ts"
  - "apps/web/src/features/time-tracking/views/shared/timer-actions.test.ts"
  - "apps/web/src/features/time-tracking/views/shared/timer-actions.ts"
  - "apps/web/src/features/time-tracking/views/shared/timer-lost-reply.test.ts"
severity: user-facing
source: enriched
---

# fix(time-tracking): ask the server whether a lost timer change landed

[#11993](https://github.com/macro-inc/macro/pull/11993), merged 2026-11-24.

## Symptom

A running timer change could be reported as failed when only its response was lost.

## Root cause

The recovery path awaited a refetch but read the rendered timer snapshot, which could still be stale.

## Fix

Read the current timer directly from the server in `running-timer.ts` before judging the mutation. Send a client-selected timer ID for starts so recovery and Undo can identify the exact timer.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/time-tracking/primitives/running-timer.test.ts` and `views/shared/timer-lost-reply.test.ts` cover stale rendered state during start, stop, and discard.

## Prior art

- [#11985](https://github.com/macro-inc/macro/pull/11985): It suppressed failure feedback when the lost update had landed.
- [#11976](https://github.com/macro-inc/macro/pull/11976): It handled a timer change whose response never arrived.
