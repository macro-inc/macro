---
pr: 12032
title: "fix(time-tracking): name a week in another year with its year"
date: 2026-11-24
area: "time-tracking"
crates:
  - "web"
paths:
  - "apps/web/src/features/time-tracking/components/week-grid.tsx"
  - "apps/web/src/features/time-tracking/components/week-stepper.tsx"
  - "apps/web/src/features/time-tracking/core/time-period.test.ts"
  - "apps/web/src/features/time-tracking/core/time-period.ts"
  - "apps/web/src/features/time-tracking/core/week.test.ts"
  - "apps/web/src/features/time-tracking/core/week.ts"
  - "apps/web/src/features/time-tracking/primitives/create-week-time.ts"
  - "apps/web/src/features/time-tracking/views/mobile/tasks-time.tsx"
  - "apps/web/src/features/time-tracking/views/tasks-time.test.tsx"
  - "apps/web/src/features/time-tracking/views/tasks-time.tsx"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: backfilled
---

# fix(time-tracking): name a week in another year with its year

[#12032](https://github.com/macro-inc/macro/pull/12032), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A week whose days fall outside the current year now shows its year (`Jan 4 – 10, 2027`), in My week and Team and in a project's week periods, the way month names already do; weeks in this year stay `Nov 23 – 29`. The My week grid's day columns now read weekday first (`Mon 23`), the order the calendar's week view uses.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/time-tracking/core/time-period.test.ts`
- `apps/web/src/features/time-tracking/core/week.test.ts`
- `apps/web/src/features/time-tracking/views/tasks-time.test.tsx`

## Prior art

_not recorded_
