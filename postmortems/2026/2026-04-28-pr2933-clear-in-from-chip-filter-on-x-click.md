---
pr: 2933
title: "fix(search): clear In/From chip filter on X click"
date: 2026-04-28
area: "search"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/filters/filter-store/query-store.ts"
severity: user-facing
source: enriched
---

# fix(search): clear In/From chip filter on X click

[#2933](https://github.com/macro-inc/macro/pull/2933), merged 2026-04-28.

## Symptom

Clicking X on a search In or From chip left the filter active.

## Root cause

`queryFilters.set` in `filter-store/query-store.ts` omitted the cleared key from a merged object. Solid merged that object into the existing store and kept the old value.

## Fix

`set` now encodes cleared fields as `undefined` so Solid deletes them. `replace` reconciles the entire compacted query state so omitted filters are removed.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
