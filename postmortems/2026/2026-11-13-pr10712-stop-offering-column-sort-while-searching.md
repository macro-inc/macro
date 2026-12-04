---
pr: 10712
title: "fix(tasks): stop offering column sort while searching"
date: 2026-11-13
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/src/features/tasks-view/AGENTS.md"
  - "apps/web/src/features/tasks-view/components/TasksControls.test.tsx"
  - "apps/web/src/features/tasks-view/components/TasksControls.tsx"
  - "apps/web/src/features/tasks-view/components/TasksDetailView.test.tsx"
  - "apps/web/src/features/tasks-view/components/task-list/TaskListHeader.test.tsx"
  - "apps/web/src/features/tasks-view/components/task-list/TaskListHeader.tsx"
  - "apps/web/src/features/tasks-view/queries/use-tasks-query.ts"
  - "apps/web/src/lib/core/internal/browser-test/task-filter-adapters.tsx"
  - "apps/web/src/lib/core/internal/browser-test/task-filter-fixture.tsx"
  - "apps/web/src/lib/core/internal/browser-test/task-filters.browser.e2e.ts"
  - "apps/web/src/lib/core/internal/browser-test/vite.config.ts"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: backfilled
---

# fix(tasks): stop offering column sort while searching

[#10712](https://github.com/macro-inc/macro/pull/10712), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Text search in the main Tasks list and project task lists keeps the search service's result order, yet the column headers and the S hotkey still changed the stored sort with no visible effect. While such a search is active, the headers now show plain labels with only a static Updated descending arrow, Sort tasks drops out of the shortcut sheet and command menu, and clearing the search brings back the stored sort and every control unchanged. CRM task lists rerun their own sorted query for search, so the tasks data source now reports whether search follows the sort and their headers keep sorting.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/tasks-view/components/TasksControls.test.tsx`
- `apps/web/src/features/tasks-view/components/TasksDetailView.test.tsx`
- `apps/web/src/features/tasks-view/components/task-list/TaskListHeader.test.tsx`
- `apps/web/src/lib/core/internal/browser-test/task-filter-adapters.tsx`
- `apps/web/src/lib/core/internal/browser-test/task-filter-fixture.tsx`
- `apps/web/src/lib/core/internal/browser-test/task-filters.browser.e2e.ts`
- `apps/web/src/lib/core/internal/browser-test/vite.config.ts`

## Prior art

_not recorded_
