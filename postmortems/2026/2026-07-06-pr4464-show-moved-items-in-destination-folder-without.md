---
pr: 4464
title: "fix(soup): show moved items in destination folder without hard refresh"
date: 2026-07-06
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/bulk-edit-entity/BulkMoveToProjectView.tsx"
  - "js/app/packages/macro-entity/src/queries/dss.ts"
  - "js/app/packages/queries/soup/normalized-cache/index.ts"
  - "js/app/packages/queries/soup/normalized-cache/operations.ts"
severity: user-facing
source: enriched
---

# fix(soup): show moved items in destination folder without hard refresh

[#4464](https://github.com/macro-inc/macro/pull/4464), merged 2026-07-06.

## Symptom

Moved items could stay missing from the destination folder until a hard refresh. Typing into the bulk move picker could freeze the app.

## Root cause

The move invalidation only reached lists already containing the moved item. In the picker, a missing parent could create a self-referencing placeholder and make `getProjectPath` loop.

## Fix

Invalidate Soup queries that reference the destination project in `queries/dss.ts`. In `BulkMoveToProjectView.tsx`, treat missing or self-referencing parents as roots and track visited IDs while walking paths.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#331](https://github.com/macro-inc/macro/pull/331): Earlier fix for project contents failing to appear after an update without a refresh.
