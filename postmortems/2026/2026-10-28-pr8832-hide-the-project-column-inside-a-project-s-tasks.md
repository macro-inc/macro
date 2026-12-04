---
pr: 8832
title: "fix(projects): hide the project column inside a project's tasks"
date: 2026-10-28
area: "projects"
crates:
  - "web"
paths:
  - "apps/web/src/features/projects/views/project-tasks-list.tsx"
  - "apps/web/src/features/tasks-view/components/task-list/TaskList.tsx"
  - "apps/web/src/features/tasks-view/components/task-list/TaskListHeader.tsx"
  - "apps/web/src/features/tasks-view/tasks-board.test.tsx"
  - "apps/web/src/features/tasks-view/tasks-view-context.tsx"
  - "apps/web/src/features/tasks-view/views/task-board-view.tsx"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: enriched
---

# fix(projects): hide the project column inside a project's tasks

[#8832](https://github.com/macro-inc/macro/pull/8832), merged 2026-10-28.

## Symptom

The Tasks tab inside a project repeated that project's selector in every row.

## Root cause

The project property visibility condition used the global Projects flag even in a project-scoped task view.

## Fix

Pass `hideTaskProject` from `ProjectTasksProvider` and use `showTaskProject` for the task list and board property. The scoped view can hide repeated project labels.

## How it was found

_not recorded_

## Prevention

Update board coverage in `apps/web/src/features/tasks-view/tasks-board.test.tsx`.

## Prior art

None found.
