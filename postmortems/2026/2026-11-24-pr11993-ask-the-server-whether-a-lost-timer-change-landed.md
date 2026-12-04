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
source: backfilled
---

# fix(time-tracking): ask the server whether a lost timer change landed

[#11993](https://github.com/macro-inc/macro/pull/11993), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A timer change whose reply was lost was still reported as failed on the live app because the check read the live timer after a refetch, and a refetch can settle before the screen's copy has caught up. The app now reads the running timer from the server directly before judging whether the change landed, and a start names its timer by the id it sends, which the server keeps, so "did it land" is an id match and Undo can discard its restarted timer by id when deleting the saved entry fails. Tests drive a refetch that settles while the screen still shows the old timer, for start, stop and discard.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/time-tracking/primitives/running-timer.test.ts`
- `apps/web/src/features/time-tracking/views/shared/timer-actions.test.ts`
- `apps/web/src/features/time-tracking/views/shared/timer-lost-reply.test.ts`

## Prior art

_not recorded_
