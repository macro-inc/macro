---
pr: 11983
title: "fix(tasks): move a timeline bar's no-time date by whole days only"
date: 2026-11-24
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/src/components/gantt/create-gantt-reschedule.ts"
  - "apps/web/src/components/gantt/gantt-bar.tsx"
  - "apps/web/src/components/gantt/gantt-time.test.ts"
  - "apps/web/src/components/gantt/gantt-time.ts"
  - "apps/web/src/features/property/utils/start-due.test.ts"
  - "apps/web/src/features/property/utils/start-due.ts"
severity: user-facing
source: backfilled
---

# fix(tasks): move a timeline bar's no-time date by whole days only

[#11983](https://github.com/macro-inc/macro/pull/11983), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Dragging a timed task or project bar on the timeline at day or hours zoom moved both ends by the exact dragged time, and the end saved without a time was then saved as the day it landed on, so a nudge of a few hours moved that date by a whole day (a due date of Nov 30 with no time, on a bar moved a few hours earlier, was saved as Nov 29). `rescheduledGanttTimes` now takes the bar's `wholeDay` end and moves it by the whole days the bar moved, measured at the start so a clock change does not shift the half-day point, rounding the other way when rounding would turn the range around; the bar and its drag label therefore show the day that is saved. `rescheduledStartDue` saves such an end at the time of day it was already held at on its new day (midnight, or the end of the day for a due date picked from a suggestion) instead of the start of the day, so a due date held at the end of its day no longer lands before a start on that day and has the server pull the start back. Week and month zoom, all-day bars and the database timeline are unchanged.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/gantt/gantt-time.test.ts`
- `apps/web/src/features/property/utils/start-due.test.ts`

## Prior art

_not recorded_
