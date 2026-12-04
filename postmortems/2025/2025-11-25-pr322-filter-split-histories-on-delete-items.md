---
pr: 322
title: "fix(splits): filter split histories on delete items"
date: 2025-11-25
area: "splits"
crates: []
paths:
  - "js/app/packages/app/component/SoupContext.tsx"
  - "js/app/packages/app/component/split-layout/history.ts"
  - "js/app/packages/app/component/split-layout/layoutManager.ts"
  - "js/app/packages/app/component/split-layout/layoutUtils.ts"
severity: user-facing
source: enriched
---

# fix(splits): filter split histories on delete items

[#322](https://github.com/macro-inc/macro/pull/322), merged 2025-11-25.

## Symptom

Back and forward navigation in a split could still select deleted entities.

## Root cause

`createNavigationEntityListShortcut` deleted entities without pruning their entries from the split histories.

## Fix

`SoupContext.tsx` passes the deleted entity IDs to `globalRemoveFromSplitHistory`, which filters every split. `createHistory` adjusts its index for removed entries, and `createSplitLayout` reattaches the split when an entry remains.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
