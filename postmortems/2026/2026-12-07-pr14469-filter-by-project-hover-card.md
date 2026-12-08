---
pr: 14469
title: "fix(tasks): filter by a project from its hover card"
date: 2026-12-07
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/src/features/property/browser-test/outside-assignee.browser.e2e.ts"
  - "apps/web/src/features/property/browser-test/outside-assignee.tsx"
  - "apps/web/src/features/property/component/EntityFilterActions.tsx"
  - "apps/web/src/features/property/component/ListPropertyValue.tsx"
  - "apps/web/src/features/property/component/UserFilterActions.tsx"
  - "apps/web/src/features/tasks-view/components/task-board-property.tsx"
  - "apps/web/src/features/tasks-view/components/task-list/TaskGridLayout.tsx"
  - "apps/web/src/features/tasks-view/components/task-list/TaskList.tsx"
  - "apps/web/src/features/tasks-view/components/task-list/TaskListEntity.tsx"
  - "apps/web/src/features/tasks-view/tasks-view-context.tsx"
  - "apps/web/src/features/tasks-view/views/task-board-view.tsx"
  - "docs/agent-guide/tasks.md"
  - "postmortems/2026/2026-12-07-pr14469-filter-by-project-hover-card.md"
severity: user-facing
source: written
---

# fix(tasks): filter by a project from its hover card

[#14469](https://github.com/macro-inc/macro/pull/14469), not merged.

## Symptom

Task project hover cards showed the project without the filtering shortcut available on assignees.

## Root cause

The hover action accepted only user references, and task list and board hosts passed callbacks only for assignees.

## Fix

Share the existing hover action between user and project references. Wire project callbacks through list and board cards to the view's Project facet, replacing filters and preserving the active tab like the assignee shortcut.

## How it was found

Compared the two hover cards on the deployed development build and traced the assignee implementation.

## Prevention

Browser regressions exercise project selection from real list and board property controls, empty projects, and hosts without filtering. The selection test fails on the previous implementation.

## Prior art

- [#11094](https://github.com/macro-inc/macro/pull/11094): Assignee shortcuts replace facets, preserve the tab, and cover lists and boards.
- [#8983](https://github.com/macro-inc/macro/pull/8983): Task projects come from the system Project property, not legacy folder IDs.
- [#5646](https://github.com/macro-inc/macro/pull/5646): Filter actions must update shared view state so query and visible selection agree.
