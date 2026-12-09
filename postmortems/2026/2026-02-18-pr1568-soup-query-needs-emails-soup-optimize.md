---
pr: 1568
title: "fix: soup query needs emails + soup optimize"
date: 2026-02-18
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/Root.tsx"
  - "js/app/packages/app/component/next-soup/create-soup-state.ts"
  - "js/app/packages/app/component/next-soup/search-context.tsx"
  - "js/app/packages/app/component/next-soup/search-utils.test.ts"
  - "js/app/packages/app/component/next-soup/search-utils.ts"
  - "js/app/packages/app/component/next-soup/soup-view/create-search-state.ts"
  - "js/app/packages/app/component/next-soup/soup-view/sort-options.ts"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-context.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/app/component/next-soup/utils.ts"
  - "js/app/packages/core/util/fuzzy.ts"
  - "js/app/packages/queries/soup/items.ts"
severity: user-facing
source: enriched
---

# fix: soup query needs emails + soup optimize

[#1568](https://github.com/macro-inc/macro/pull/1568), merged 2026-02-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Wrap the app in `SearchProvider` and add shared Soup search logic in `search-context.tsx` and `search-utils.ts`. The shared utilities cover pool intersection, fresh ranking, and fuzzy name highlights.

## How it was found

_not recorded_

## Prevention

Added `next-soup/search-utils.test.ts` for the shared search utilities.

## Prior art

None found.
