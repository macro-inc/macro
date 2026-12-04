---
pr: 9099
title: "fix(tasks): name Gantt project groups and fall back when Projects is off"
date: 2026-10-29
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/src/features/tasks-view/tasks-gantt.tsx"
  - "apps/web/src/features/tasks-view/tasks-view-context.tsx"
  - "apps/web/src/features/tasks-view/views/task-gantt-view.tsx"
severity: user-facing
source: backfilled
---

# fix(tasks): name Gantt project groups and fall back when Projects is off

[#9099](https://github.com/macro-inc/macro/pull/9099), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

Grouping tasks by Project put every task under "No Project" even when the row's Project column showed one. #8983 fixed the cause on the server (Soup's `project` grouping keys on the Project property now) and taught the list header to show project names, but two pieces were left: the Gantt header still prints the raw initiative id for each project group, and when Projects is off a persisted or saved `project` grouping only fell back to Status in the board layout, so the list and Gantt would show groups whose labels all resolve to "Project".

## Fix

- `task-gantt-view.tsx`, `tasks-gantt.tsx`: the Gantt resolves project group names through `usePropertyEntityDisplay`, the same read the list header and a task's Project cell use, and shows the project icon instead of a folder.
- `tasks-view-context.tsx`: when Projects is off, a persisted or saved `project` grouping falls back to Status in every layout, as the board already did; the persisted value is kept for when the flag turns on.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
