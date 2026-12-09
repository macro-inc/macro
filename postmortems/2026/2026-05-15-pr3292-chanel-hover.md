---
pr: 3292
title: "fix(ui): chanel hover"
date: 2026-05-15
area: "ui"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/views/tasks/TaskListEntity.tsx"
  - "js/app/packages/app/index.css"
  - "js/app/packages/entity/src/composed/ListEntity.tsx"
  - "js/app/packages/theme/constants.ts"
  - "js/app/packages/ui/components/Layer.tsx"
severity: user-facing
source: enriched
---

# fix(ui): chanel hover

[#3292](https://github.com/macro-inc/macro/pull/3292), merged 2026-05-15.

## Symptom

Focused Soup rows could lose their highlight when the containing panel was inactive.

## Root cause

The row highlight expression in `soup-view.tsx` required both panel activity and row focus.

## Fix

Derive the highlighted state from row focus alone. Add inset hover rings in `ListEntity.tsx`, `TaskListEntity.tsx` and the shared list CSS. The diff also adjusts the rail color and theme palette.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
