---
pr: 11985
title: "fix(time-tracking): say nothing when a lost timer change landed"
date: 2026-11-24
area: "time-tracking"
crates:
  - "web"
paths:
  - "apps/web/src/features/time-tracking/primitives/running-timer.test.ts"
  - "apps/web/src/features/time-tracking/primitives/running-timer.ts"
  - "apps/web/src/features/time-tracking/queries/write-result.ts"
  - "apps/web/src/features/time-tracking/views/shared/timer-actions.test.ts"
  - "apps/web/src/features/time-tracking/views/shared/timer-actions.ts"
  - "apps/web/src/features/time-tracking/views/shared/timer-lost-reply.test.ts"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: backfilled
---

# fix(time-tracking): say nothing when a lost timer change landed

[#11985](https://github.com/macro-inc/macro/pull/11985), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

After a timer change's reply was lost, the app re-read the timer and showed the change had gone through, but still said it could not change the timer and to try again. Each timer write that gets no answer now re-reads the timer itself and counts as done when the server holds what it asked for (a timer on that task, at the asked start for Undo's restart, or no such timer after a stop or discard), returning committed with no reply, so callers say nothing: no failure, and no saved-entry toast or Undo, since the reply that held them is lost; a failed re-read keeps the failure, and Undo still stops at the first step that did not land.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/time-tracking/primitives/running-timer.test.ts`
- `apps/web/src/features/time-tracking/views/shared/timer-actions.test.ts`
- `apps/web/src/features/time-tracking/views/shared/timer-lost-reply.test.ts`

## Prior art

_not recorded_
