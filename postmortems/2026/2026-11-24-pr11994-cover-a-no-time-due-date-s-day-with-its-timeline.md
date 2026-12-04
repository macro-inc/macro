---
pr: 11994
title: "fix(tasks): cover a no-time due date's day with its timeline bar"
date: 2026-11-24
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/src/components/gantt/gantt-bar.test.ts"
  - "apps/web/src/components/gantt/gantt-bar.tsx"
  - "apps/web/src/components/gantt/gantt-time.test.ts"
  - "apps/web/src/components/gantt/gantt-time.ts"
  - "apps/web/src/features/property/utils/start-due.test.ts"
  - "apps/web/src/features/property/utils/start-due.ts"
severity: user-facing
source: backfilled
---

# fix(tasks): cover a no-time due date's day with its timeline bar

[#11994](https://github.com/macro-inc/macro/pull/11994), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A timed task or project bar whose due date was saved without a time ended at that date's stored instant, its midnight, so the bar stopped where the due day begins (Nov 24 10 AM → Nov 26 drew only to the start of Nov 26) and its start could not be dragged onto that day, while an all-day bar with the same dates covers it. `Gantt.Bar` now draws an end saved without a time over its whole day (a due date to the end of its day, a start from the start of its day), so the drag maths, drag label and hover title all work on the covered day; the start edge stops on the grid before such a due date.

On save, `rescheduledStartDue` holds a start without a time at the start of its new day and orders the saves by that saved start, so a start held at the end of a day (as the server leaves one it pulled back to a suggestion's due date) is never saved after a timed due date on its day. A start dragged after a due date without a time on that due date's own day holds the due date at the end of the day, still without a time and saved first, so the server does not pull the start back to its midnight. Week and month zoom, all-day bars and the database timeline are unchanged.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/gantt/gantt-bar.test.ts`
- `apps/web/src/components/gantt/gantt-time.test.ts`
- `apps/web/src/features/property/utils/start-due.test.ts`

## Prior art

_not recorded_
