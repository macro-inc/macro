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
source: enriched
---

# fix(tasks): move a timeline bar's no-time date by whole days only

[#11983](https://github.com/macro-inc/macro/pull/11983), merged 2026-11-24.

## Symptom

Dragging a timed timeline bar by a few hours could move its untimed endpoint by a whole date.

## Root cause

The timeline applied the same elapsed-time displacement to both endpoints and then saved the untimed endpoint using the day it landed on.

## Fix

Use whole-day displacement for the untimed endpoint in `gantt-time.ts`, including range ordering checks. In `start-due.ts`, preserve that endpoint's existing clock time on its new day.

## How it was found

_not recorded_

## Prevention

Add timeline and persisted-date cases in `components/gantt/gantt-time.test.ts` and `features/property/utils/start-due.test.ts`.

## Prior art

- [#11977](https://github.com/macro-inc/macro/pull/11977): Distinguished timeline endpoints stored as dates without times.
