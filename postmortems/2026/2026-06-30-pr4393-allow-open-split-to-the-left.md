---
pr: 4393
title: "fix(split): allow open split to the left"
date: 2026-06-30
area: "split"
crates: []
paths:
  - "js/app/packages/app/component/split-layout/components/SplitHeader.tsx"
  - "js/app/packages/app/component/split-layout/layout.ts"
  - "js/app/packages/app/component/split-layout/layoutManager.ts"
  - "js/app/packages/app/component/split-layout/tests/layoutManager.test.ts"
  - "js/app/packages/icon/wide-newSplit.svg"
severity: user-facing
source: enriched
---

# fix(split): allow open split to the left

[#4393](https://github.com/macro-inc/macro/pull/4393), merged 2026-06-30.

## Symptom

The split header's open-left action needed to create and activate a split at a specific position.

## Root cause

`SplitHeaderContextMenu` rebuilt the content array, reconciled the whole layout, and looked up the new split by index.

## Fix

`layoutManager.ts` adds optional indexed insertion and carries it through `layout.ts`. `SplitHeader.tsx` directly creates and activates the split at the requested index with duplicates enabled for that action.

## How it was found

_not recorded_

## Prevention

`js/app/packages/app/component/split-layout/tests/layoutManager.test.ts` adds indexed insertion tests covering order, duplicates, and activation.

## Prior art

None found.
