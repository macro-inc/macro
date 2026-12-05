---
pr: 3266
title: "fix(soup-task-view): add single click header logic"
date: 2026-05-14
area: "soup-task-view"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/create-sort-state.ts"
  - "js/app/packages/app/component/next-soup/soup-view/views/tasks/TaskListHeader.tsx"
severity: user-facing
source: enriched
---

# fix(soup-task-view): add single click header logic

[#3266](https://github.com/macro-inc/macro/pull/3266), merged 2026-05-14.

## Symptom

Clicking the active task table sort header did not toggle its direction.

## Root cause

In `TaskListHeader.tsx`, each click called `setAll([id])`, and the sort state did not track a reversed comparator.

## Fix

The header now flips the direction when its field is active and selects the field when it is inactive. `create-sort-state.ts` tracks the reversed flag and applies it to the comparator, and the header reflects it in the arrow.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
