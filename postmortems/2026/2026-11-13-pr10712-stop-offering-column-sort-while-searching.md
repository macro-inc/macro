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
source: enriched
---

# fix(tasks): stop offering column sort while searching

[#10712](https://github.com/macro-inc/macro/pull/10712), merged 2026-11-13.

## Symptom

Changing the sort in a text search in Tasks or project tasks could change the stored preference without moving any results.

## Root cause

These lists used search-service order while exposing the normal sortable headers and sort shortcut.

## Fix

`TaskListHeader.tsx` shows a static Updated order when the data source does not sort search. `TasksControls.tsx` hides the sort shortcut during a search. CRM retains sortable headers for queries that apply the sort.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/tasks-view/components/TasksControls.test.tsx` and `components/task-list/TaskListHeader.test.tsx` cover search controls and headers.

## Prior art

None found.
