---
pr: 7384
title: "fix(tasks): improve project assignment from task and project views"
date: 2026-10-02
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/components/SplitFileMenu.tsx"
  - "apps/web/src/features/block-md/component/InlineTaskProperties.tsx"
  - "apps/web/src/features/block-md/component/sidepanel/MarkdownSidePanelSections.tsx"
  - "apps/web/src/features/projects/queries/create-project-task.ts"
  - "apps/web/src/features/projects/task-project-property.tsx"
  - "apps/web/src/features/projects/views/add-project-tasks.test.tsx"
  - "apps/web/src/features/projects/views/add-project-tasks.tsx"
  - "apps/web/src/features/projects/views/project-assignment.tsx"
  - "apps/web/src/features/projects/views/project-tasks-list.tsx"
  - "apps/web/src/features/projects/views/project-workspace.tsx"
  - "apps/web/src/features/projects/views/task-project-property.tsx"
  - "apps/web/src/features/property/editors/selectors/PropertyEntitySelector.tsx"
  - "apps/web/src/features/property/editors/selectors/types.ts"
  - "apps/web/src/features/soup/createSoupEntityActions.ts"
  - "apps/web/src/features/tasks-view/components/task-list/TaskList.tsx"
  - "docs/AGENT_GUIDE/tasks.md"
severity: user-facing
source: backfilled
---

# fix(tasks): improve project assignment from task and project views

[#7384](https://github.com/macro-inc/macro/pull/7384), merged 2026-10-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Make task project membership editable from a Project property in task details and an “Add to project…” action in task menus and the selection toolbar’s Actions menu, removing the standalone “Set project” button.

Projects now offer “Add existing tasks” beside “New task,” with multi-select, existing-member exclusion, a notice when tasks move between projects, and retryable partial failures. Verified the property, menu handoffs, bulk Actions, search, selection, and cancellation in the deployed Safari preview; 110 focused tests, TypeScript checking, and `just check` pass.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/projects/views/add-project-tasks.test.tsx`

## Prior art

_not recorded_
