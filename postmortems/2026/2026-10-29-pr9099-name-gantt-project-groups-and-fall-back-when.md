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
source: enriched
---

# fix(tasks): name Gantt project groups and fall back when Projects is off

[#9099](https://github.com/macro-inc/macro/pull/9099), merged 2026-10-29.

## Symptom

Gantt Project groups showed raw identifiers. With Projects disabled, saved Project grouping could still produce unusable groups in list and Gantt views.

## Root cause

The Gantt header lacked a project name resolver, and the fallback from Project to Status applied only to the board.

## Fix

Use `usePropertyEntityDisplay` and the project icon in the Gantt group headers. Apply the Status fallback in `tasks-view-context.tsx` across layouts while keeping the saved Project choice.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#8983](https://github.com/macro-inc/macro/pull/8983): Changed project grouping on the backend and added project labels to list headers.
