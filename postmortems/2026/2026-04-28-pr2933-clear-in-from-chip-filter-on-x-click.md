---
pr: 2933
title: "fix(search): clear In/From chip filter on X click"
date: 2026-04-28
area: "search"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/filters/filter-store/query-store.ts"
severity: user-facing
source: backfilled
---

# fix(search): clear In/From chip filter on X click

[#2933](https://github.com/macro-inc/macro/pull/2933), merged 2026-04-28.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`queryFilters.set` was calling `setState('include', prev => mergeFields(prev, …))`. `mergeFields` correctly produced a new object without the cleared key, but Solid's `setState` *merges* the returned object into the existing one — so the dropped key stuck around and chip-cleared filters never actually cleared. The X on Type/Importance chips appeared to work because that path goes through `queryFilters.replace`, which had the same problem but was masked by always sending a fresh state.

Switch `set()` to a partial update where deletions are encoded as `undefined` (Solid's store removes those keys), and `replace()` to use `reconcile()` so it actually replaces. Also close the searchable chip popup on X click so the chip-alive-while-popup-open gate in `pushSearchableChip` doesn't keep the empty chip around.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
