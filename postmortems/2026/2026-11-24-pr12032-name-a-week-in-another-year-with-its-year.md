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
source: enriched
---

# fix(time-tracking): name a week in another year with its year

[#12032](https://github.com/macro-inc/macro/pull/12032), merged 2026-11-24.

## Symptom

Week headings outside the current year omitted the year in My week, Team, and project periods.

## Root cause

The week formatter displayed only its start and end days.

## Fix

`time-period.ts` and `week.ts` include the year for a week outside the current year. `week-grid.tsx` puts the weekday before the day number.

## How it was found

_not recorded_

## Prevention

`time-period.test.ts`, `week.test.ts`, and `tasks-time.test.tsx` update date label coverage.

## Prior art

None found.
