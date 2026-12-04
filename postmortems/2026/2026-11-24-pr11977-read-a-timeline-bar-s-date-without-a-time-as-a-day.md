---
pr: 11977
title: "fix(tasks): read a timeline bar's date without a time as a day"
date: 2026-11-24
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/src/components/gantt/gantt-bar.test.ts"
  - "apps/web/src/components/gantt/gantt-bar.tsx"
  - "apps/web/src/components/gantt/gantt-time.test.ts"
  - "apps/web/src/components/gantt/gantt-time.ts"
  - "apps/web/src/features/projects/queries/project-timeline.test.ts"
  - "apps/web/src/features/projects/queries/project-timeline.ts"
  - "apps/web/src/features/projects/views/projects-collection.tsx"
  - "apps/web/src/features/tasks-view/queries/task-gantt.test.ts"
  - "apps/web/src/features/tasks-view/queries/task-gantt.ts"
  - "apps/web/src/features/tasks-view/tasks-gantt.tsx"
severity: user-facing
source: backfilled
---

# fix(tasks): read a timeline bar's date without a time as a day

[#11977](https://github.com/macro-inc/macro/pull/11977), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A task or project timeline bar whose start or due date was saved without a time, while the other end has one, named that end with a time in its tooltip, accessible name and drag label (`Nov 24, 12 AM → Nov 27, 8 PM`), where the dates pill and the list cell read `Nov 24 → Nov 27, 8 PM`. `Gantt.Bar` now takes a `wholeDay` end, which the task and project timelines pass from the ends they already compute for rescheduling, and reads that end as its day, following the pill's rules (a whole-day start on the due date's day adds nothing). Bars without it, including the database timeline's, are unchanged.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/gantt/gantt-bar.test.ts`
- `apps/web/src/components/gantt/gantt-time.test.ts`
- `apps/web/src/features/projects/queries/project-timeline.test.ts`
- `apps/web/src/features/tasks-view/queries/task-gantt.test.ts`

## Prior art

_not recorded_
