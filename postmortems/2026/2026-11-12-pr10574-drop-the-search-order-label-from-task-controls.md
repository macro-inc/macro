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
source: backfilled
---

# fix(tasks): drop the search order label from task controls

[#10574](https://github.com/macro-inc/macro/pull/10574), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

While a search is active, the Tasks header hides its sort control but put a clipped "Search order" label in its place, the mobile drawer showed a bare "Search ordering" heading, and the board's drag overlay said the board was sorted by "search order", even though the chosen sort does not apply to search results in the main Tasks and project lists. This removes the label and the drawer heading, leaving Group on its own in the view-options group, and has the board's drag overlay say "Move here" during a search.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/tasks-view/components/TasksControls.test.tsx`
- `apps/web/src/lib/core/internal/browser-test/task-filter-fixture.tsx`
- `apps/web/src/lib/core/internal/browser-test/task-filters.browser.e2e.ts`

## Prior art

_not recorded_
