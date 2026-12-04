---
pr: 12806
title: "fix(time-tracking): keep a running timer's count from jumping back"
date: 2026-12-01
area: "time-tracking"
crates:
  - "web"
paths:
  - "apps/web/src/features/time-tracking/core/timer-clock.ts"
  - "apps/web/src/features/time-tracking/primitives/running-timer-cache.test.ts"
  - "apps/web/src/features/time-tracking/primitives/running-timer.test.ts"
  - "apps/web/src/features/time-tracking/primitives/running-timer.ts"
  - "apps/web/src/features/time-tracking/queries/timer.ts"
  - "apps/web/src/features/time-tracking/task-timer-tool.tsx"
  - "apps/web/src/features/time-tracking/views/mobile/task-time-sheet.tsx"
  - "apps/web/src/features/time-tracking/views/task-time-desktop.tsx"
  - "apps/web/src/features/time-tracking/views/task-timer-button.test.tsx"
  - "apps/web/src/features/time-tracking/views/task-timer-button.tsx"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: enriched
---

# fix(time-tracking): keep a running timer's count from jumping back

[#12806](https://github.com/macro-inc/macro/pull/12806), merged 2026-12-01.

## Symptom

A running timer could jump back to near zero after returning to a task, while the final logged time was correct.

## Root cause

The client paired a replayed cache response's old `serverNow` with the current device time, resetting the clock offset by the response's age.

## Fix

Take clock samples only from fresh network responses in `createRunningTimerQuery`. Separate that sample timing from any later cache replay.

## How it was found

_not recorded_

## Prevention

Cover cached and rerun results in `running-timer-cache.test.ts` and `running-timer.test.ts`, with button behavior in `task-timer-button.test.tsx`.

## Prior art

None found.
