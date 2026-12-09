---
pr: 3475
title: "fix(mobile): squeeze unread indicator"
date: 2026-05-21
area: "mobile"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/views/tasks/TaskListEntity.tsx"
  - "js/app/packages/entity/src/composed/ListEntity.css"
  - "js/app/packages/entity/src/composed/ListEntity.tsx"
severity: user-facing
source: enriched
---

# fix(mobile): squeeze unread indicator

[#3475](https://github.com/macro-inc/macro/pull/3475), merged 2026-05-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`js/app/packages/entity/src/composed/ListEntity.css` reduces horizontal unread-indicator padding from 8 px to 7 px. Adjust row margins in `ListEntity.tsx` and `TaskListEntity.tsx` for mobile spacing.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
