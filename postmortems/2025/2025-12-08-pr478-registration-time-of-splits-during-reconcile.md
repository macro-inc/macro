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
source: backfilled
---

# fix(layout): registration time of splits during reconcile

[#478](https://github.com/macro-inc/macro/pull/478), merged 2025-12-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Browser navigation (back/forward) would not preserve split order correctly when split changed is not the last one.
This happens because we order splits in Resize.Panel not by their array position, but by their mount-time order.
Since SplitManager `reconcile` add's the changed split last, it will mount in the incorrect position.
Registering a new split with an index should put them in the correct order.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `js/app/packages/app/component/split-layout/tests/layoutManager.test.ts`

## Prior art

_not recorded_
