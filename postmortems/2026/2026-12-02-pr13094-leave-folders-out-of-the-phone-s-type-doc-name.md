---
pr: 13094
title: "fix(search): leave folders out of the phone's type:doc name results"
date: 2026-12-02
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/category-search-filters.ts"
  - "apps/web/src/features/command/mobile/MobileSearchResults.test.tsx"
  - "apps/web/src/features/command/mobile/MobileSearchResults.tsx"
  - "docs/agent-guide/search.md"
severity: user-facing
source: backfilled
---

# fix(search): leave folders out of the phone's type:doc name results

[#13094](https://github.com/macro-inc/macro/pull/13094), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

On a phone, typing `type:doc birds` into Search listed folders among the name results under **Search full text for “…”**. `type:doc` narrows the phone's name search to the Documents category, which also lists folders, databases and forms, as Command-K's Documents tab does. The desktop Search view's `type:doc` lists documents only, so the phone's name search for `type:doc` now leaves those buckets out (`searchIndexLeavesOut`, beside the index-to-category map), and its empty line says Loading rather than No results while only such rows have loaded. Command-K's Documents category is unchanged.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/command/mobile/MobileSearchResults.test.tsx`

## Prior art

_not recorded_
