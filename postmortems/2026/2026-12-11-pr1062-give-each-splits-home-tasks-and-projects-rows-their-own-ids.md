---
pr: 1062
title: "fix(lists): give each split's Home, Tasks and Projects rows their own ids for screen readers"
date: 2026-12-11
area: "lists"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/record-projects-adapter.test.tsx"
  - "apps/web/src/features/home/components/HomeDateGroupHeader.tsx"
  - "apps/web/src/features/home/components/HomeList.tsx"
  - "apps/web/src/features/notifications-inbox/views/notifications-view.tsx"
  - "apps/web/src/features/projects/project-row.tsx"
  - "apps/web/src/features/projects/views/projects-collection.test.tsx"
  - "apps/web/src/features/projects/views/projects-list.tsx"
  - "apps/web/src/features/tasks-view/components/task-list/TaskGroupHeader.test.tsx"
  - "apps/web/src/features/tasks-view/components/task-list/TaskGroupHeader.tsx"
  - "apps/web/src/features/tasks-view/components/task-list/TaskList.tsx"
  - "apps/web/src/features/tasks-view/components/task-list/TaskListEntity.tsx"
  - "apps/web/src/features/tasks-view/components/task-list/task-tree-rows.test.tsx"
  - "apps/web/tests/functional/task-columns-scroll.spec.ts"
  - "apps/web/tests/functional/task-columns.spec.ts"
  - "apps/web/tests/functional/task-tree.spec.ts"
severity: user-facing
source: written
---

# fix(lists): give each split's Home, Tasks and Projects rows their own ids for screen readers

[#1062](https://github.com/macro-inc/macro-internal/pull/1062).

## Symptom

With two splits of Home, Tasks or Projects open, arrowing through the second
list made a screen reader follow the first split's rows: the row it announced,
and that row's states, came from the other list.

## Root cause

Each list rendered its rows, group and date headers, sections and load-more
rows with their list key as the DOM `id`, and its `role="grid"` named the
focused row with `aria-activedescendant={list.focus.key()}`. Two splits of the
same view render the same keys, so the id reference resolved to the first
matching element in the document: the first split's row. This is the defect
#991 fixed for Notifications, in three more lists.

## Fix

Each list takes a per-instance prefix from `createUniqueId` and builds every
row id it renders, and `aria-activedescendant`, with `rowElementId(key)`.
`TaskGroupHeader`, `HomeDateGroupHeader` and `TaskListEntity` take the element
id as an `id` prop; `ProjectRow`'s `rowId`, used only as the element id, became
`id`. The list key stays the logical key for focus, selection, menus and drag
and drop. The Tasks jsdom test and the three Tasks functional specs, which
found rows by `row:<task>` ids, now match the end of the id.

A channel's Calls list is unchanged: the app won't open the same channel in a
second split, and two channels' Calls rows never share a key (checked on dev:
two channels' Calls lists already resolved every step to their own row).

## How it was found

Spotted while fixing #991, then confirmed on dev with Chrome's accessibility
tree as a screen reader proxy: in the second split of each list, every arrow
step resolved to a row outside that list; on this branch every step in both
splits resolved to that list's focused row.

## Prevention

No new test: this is ARIA wiring inside each view, which the web testing rules
keep out of jsdom, and no CI-wired browser suite opens two splits of these
views. The existing Tasks jsdom test now resolves `aria-activedescendant`
through `document.getElementById` and checks the row is inside its own grid,
so a list whose element ids and active descendant drift apart fails there.

## Prior art

- [#991](https://github.com/macro-inc/macro-internal/pull/991): the same fix for Notifications splits; this follows it list by list.
- [#978](https://github.com/macro-inc/macro-internal/pull/978): the same duplicate ids made the Notifications scroll hold measure the other split's card.
- [#631](https://github.com/macro-inc/macro-internal/pull/631): the CRM record list's grid, later given a `createUniqueId` prefix, which the Agents sidebar shares.
