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
source: enriched
---

# fix(tasks): read a timeline bar's date without a time as a day

[#11977](https://github.com/macro-inc/macro/pull/11977), merged 2026-11-24.

## Symptom

A date-only end of a task or project timeline bar could appear as midnight in its tooltip, accessible name, or drag label.

## Root cause

`GanttBar` formatted both ends as timed instants even when one had been saved without a time.

## Fix

`gantt-bar.tsx` passes the `wholeDay` end into `gantt-time.ts` formatting. Task and project timelines derive that end from their existing rescheduling data.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/gantt/gantt-bar.test.ts` and `gantt-time.test.ts` cover the date-only formatting. Project and task timeline query tests cover propagation.

## Prior art

None found.
