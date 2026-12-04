---
pr: 478
title: "fix(layout): registration time of splits during reconcile"
date: 2025-12-08
area: "layout"
crates: []
paths:
  - "js/app/packages/app/component/split-layout/SplitLayout.tsx"
  - "js/app/packages/app/component/split-layout/layoutManager.ts"
  - "js/app/packages/app/component/split-layout/tests/layoutManager.test.ts"
  - "js/app/packages/core/component/Resize/Resize.tsx"
  - "js/app/packages/core/component/Resize/solver.ts"
  - "js/app/packages/core/component/Resize/types.ts"
severity: user-facing
source: enriched
---

# fix(layout): registration time of splits during reconcile

[#478](https://github.com/macro-inc/macro/pull/478), merged 2025-12-08.

## Symptom

Browser Back or Forward could move a replaced split to the end of the layout when the changed split was in the middle.

## Root cause

In `Resize.tsx`, panels were registered in mount order. The split manager mounted the replacement late during `reconcile`, even when it belonged between two existing panels.

## Fix

The split layout passes the array index to `Resize.Panel` so registration can place it in the intended order. The layout manager looks up existing splits in a snapshot taken before reconciliation mutates the list.

## How it was found

_not recorded_

## Prevention

`js/app/packages/app/component/split-layout/tests/layoutManager.test.ts` now replaces the middle of three splits, reconciles back, and checks the order in both states.

## Prior art

- [#171](https://github.com/macro-inc/macro/pull/171): addressed default split creation in the same reconciliation path.
