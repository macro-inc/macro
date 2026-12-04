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
source: enriched
---

# fix(tasks): stop offering date column sort during a CRM task search

[#13128](https://github.com/macro-inc/macro/pull/13128), merged 2026-12-02.

## Symptom

The CRM task list let users activate Due date sorting during a text search even as the rows stayed ordered by Updated.

## Root cause

`taskSoupSort` replaced date sorts during a search, but `TaskListHeader` treated every column as sortable when CRM reran the list query.

## Fix

Share `searchKeepsTaskSort` between `task-query.ts` and `TaskListHeader.tsx`. Disable the date header during a search and show the arrow on the effective Updated sort.

## How it was found

The PR body records a dev request with `UPDATED_AT` while Due date appeared selected.

## Prevention

`TaskListHeader.test.tsx` covers the CRM search header controls.

## Prior art

None found.
