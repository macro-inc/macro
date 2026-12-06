---
pr: 13642
title: "fix(teammate-sidebar): give task titles room in the teammate's Tasks pane"
date: 2026-12-04
area: "teammate-sidebar"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/tasks-view/AGENTS.md"
  - "apps/web/src/features/tasks-view/components/task-list/TaskGridLayout.tsx"
  - "apps/web/src/features/tasks-view/components/task-list/TaskList.tsx"
  - "apps/web/src/features/tasks-view/components/task-list/TaskListEntity.tsx"
  - "apps/web/src/features/tasks-view/components/task-list/TaskListHeader.tsx"
  - "apps/web/src/features/tasks-view/tasks-view-context.tsx"
  - "apps/web/src/features/teammate-sidebar/AGENTS.md"
  - "apps/web/src/features/teammate-sidebar/browser-test/sidebar.browser.e2e.ts"
  - "apps/web/src/features/teammate-sidebar/views/panes/tasks-pane.tsx"
severity: user-facing
source: written
---

# fix(teammate-sidebar): give task titles room in the teammate's Tasks pane

[#13642](https://github.com/macro-inc/macro/pull/13642), merged 2026-12-04.

## Symptom

In a teammate's DM, the sidebar's Tasks pane cut every task title to about
eight letters ("Moss se…") at its default 360px width.

## Root cause

The pane embeds the shared task list, whose rows always keep the Due date,
Project and Assignees columns as icons below 840px. At 360px those, plus the
leading priority and status icons, left the title about 75px. Assignees was
pure repetition there: the pane lists only the teammate's own tasks.

## Fix

`TasksViewProvider` takes `hideTaskAssignees` beside `hideTaskProject`; the
list derives its row and header columns from both. The Tasks pane sets both,
giving a title about 256px.

## How it was found

QA pass over agent teammates on a local stack.

## Prevention

The sidebar browser suite checks the pane's rows have no Assignees or Project
column and that a title is wider than 150px, on desktop and phone.

## Prior art

None found for task rows. Closest: #9092 (a sidebar title with no definite
width collapsed to one letter) and #13211 (a sibling group that would not
shrink crowded out a label): both gave the text the leftover width rather
than truncating first.
