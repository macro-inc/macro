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
source: enriched
---

# fix(tasks): improve project assignment from task and project views

[#7384](https://github.com/macro-inc/macro/pull/7384), merged 2026-10-02.

## Symptom

Task project assignment used a standalone Set project action and projects lacked a way to add several existing tasks at once.

## Root cause

_not recorded_

## Fix

Expose assignment through a Project property and the task and selection action menus. Add the existing-task picker in project views with multiselect, existing-member exclusion, a move notice and retryable partial failures.

## How it was found

_not recorded_

## Prevention

Add picker coverage in `features/projects/views/add-project-tasks.test.tsx`.

## Prior art

None found.
