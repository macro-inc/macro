---
pr: 10574
title: "fix(tasks): drop the search order label from task controls"
date: 2026-11-12
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/src/features/tasks-view/components/TasksControls.test.tsx"
  - "apps/web/src/features/tasks-view/components/TasksControls.tsx"
  - "apps/web/src/features/tasks-view/components/TasksFilterDrawer.tsx"
  - "apps/web/src/features/tasks-view/views/task-board-view.tsx"
  - "apps/web/src/lib/core/internal/browser-test/task-filter-fixture.tsx"
  - "apps/web/src/lib/core/internal/browser-test/task-filters.browser.e2e.ts"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: enriched
---

# fix(tasks): drop the search order label from task controls

[#10574](https://github.com/macro-inc/macro/pull/10574), merged 2026-11-12.

## Symptom

Searching Tasks showed a clipped Search order label, an empty mobile heading, and misleading board drag text.

## Root cause

The controls replaced the hidden sort picker with explanatory text, and the drag overlay described search as an applied sort.

## Fix

Remove the placeholder label and mobile heading in `TasksControls.tsx`. Use “Move here” in the board overlay while searching.

## How it was found

_not recorded_

## Prevention

Update `TasksControls.test.tsx` and `task-filters.browser.e2e.ts`.

## Prior art

None found.
