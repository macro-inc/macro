---
pr: 13128
title: "fix(tasks): stop offering date column sort during a CRM task search"
date: 2026-12-02
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/src/features/tasks-view/AGENTS.md"
  - "apps/web/src/features/tasks-view/components/task-list/TaskListHeader.test.tsx"
  - "apps/web/src/features/tasks-view/components/task-list/TaskListHeader.tsx"
  - "apps/web/src/features/tasks-view/constants.ts"
  - "apps/web/src/features/tasks-view/primitives/create-tasks-view-search.test.ts"
  - "apps/web/src/features/tasks-view/primitives/create-tasks-view-search.ts"
  - "apps/web/src/features/tasks-view/queries/task-query.test.ts"
  - "apps/web/src/features/tasks-view/queries/task-query.ts"
  - "apps/web/src/features/tasks-view/tasks-view-context.tsx"
  - "apps/web/src/lib/queries/soup/graphql/first-page.goldens.json"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: backfilled
---

# fix(tasks): stop offering date column sort during a CRM task search

[#13128](https://github.com/macro-inc/macro/pull/13128), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

CRM task lists search by rerunning their own query, so their column headers keep sorting during a search. That query swaps a due or start date sort for Updated, newest first (`taskSoupSort`). So during a CRM task search, the Due date header still toggled and showed its arrow while the rows kept Updated order. On dev, clicking Due date mid-search made it the active header but sent `sortMethod: UPDATED_AT`. The same click without a search sends a property sort.

## Fix

- `searchKeepsTaskSort` (tasks-view `constants.ts`) states which sorts a rerun search keeps: all but date sorts. `taskSoupSort` and `TaskListHeader` both use it.
- `TaskListHeader`: during a search, a column sorts only when the source reruns the list's query and keeps that column's sort. For CRM that means Task and Updated. Due date and Start date show plain labels. When a date sort is selected, Updated shows the descending arrow, the order the rows are actually in. Clicking Updated in that state turns it to oldest first: `setPrimarySort` takes an optional direction for it. Without that, the first click would set newest first again and change nothing on screen. The main Tasks and project lists already show every column this way while the search service orders the results.
- Tests: CRM search keeps Task and Updated sortable, Due date turns plain, Updated shows active in place of a selected date sort, and clicking it reverses. The changed case fails on main. `setPrimarySort` sets a given direction and never reverses a date sort.
- `taskSoupSort` applies a stored reversal only to a sort the search keeps. A saved date sort marked reversed used to search Updated oldest first, while the header says newest first. A query test covers it. The recorded first pages for the four reversed date sorts under a scoped search (`first-page.goldens.json`) change from ASC to DESC to match; nothing else in the recordings moves.
- The `tasks-view/AGENTS.md` and `docs/agent-guide/tasks.md` lines on sorting during a search now say this. They name the Due date header, since task lists have no Start date column.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/tasks-view/components/task-list/TaskListHeader.test.tsx`
- `apps/web/src/features/tasks-view/primitives/create-tasks-view-search.test.ts`
- `apps/web/src/features/tasks-view/queries/task-query.test.ts`

## Prior art

_not recorded_
