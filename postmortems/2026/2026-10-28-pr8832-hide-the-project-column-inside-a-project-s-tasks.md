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
source: backfilled
---

# fix(projects): hide the project column inside a project's tasks

[#8832](https://github.com/macro-inc/macro/pull/8832), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

Inside a project's Tasks tab, every row showed a Project selector with the same project name. It's redundant there.

## Fix

- `TasksViewProvider` takes `hideTaskProject`; the context exposes `showTaskProject` (Projects enabled and not hidden).
- The task list column, its header, the narrow-row pill, and the board-card Project property use `showTaskProject` instead of `projectsEnabled`. "Add to project…" actions and the regular Tasks view are unchanged.
- `ProjectTasksProvider` sets `hideTaskProject`.
- `docs/agent-guide/tasks.md` notes the project Tasks tab hides the column.


<div><a href="https://cursor.com/agents/bc-9415948c-9644-473d-a1bb-b4591e59b88c?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-9415948c-9644-473d-a1bb-b4591e59b88c&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/tasks-view/tasks-board.test.tsx`

## Prior art

_not recorded_
