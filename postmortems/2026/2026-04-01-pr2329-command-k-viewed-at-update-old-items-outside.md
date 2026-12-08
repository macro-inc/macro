---
pr: 2329
title: "fix: command k viewed at update old items outside normy cache"
date: 2026-04-01
area: "repo"
crates: []
paths:
  - "js/app/packages/core/context/quickAccess/QuickAccessProvider.tsx"
  - "js/app/packages/core/internal/trackBlockOpened.ts"
  - "js/app/packages/queries/soup/normalized-cache/operations.ts"
  - "js/app/packages/queries/soup/recently-viewed.ts"
severity: user-facing
source: enriched
---

# fix: command k viewed at update old items outside normy cache

[#2329](https://github.com/macro-inc/macro/pull/2329), merged 2026-04-01.

## Symptom

Opening an older result in Command-K could fail to update its viewed time immediately.

## Root cause

The recently viewed query required a full Soup item, which was unavailable at write time for items missing from the normalized cache.

## Fix

Store a smaller recently viewed record and have `QuickAccessProvider.tsx` read the ID and viewed time directly. In `js/app/packages/core/internal/trackBlockOpened.ts`, update optimistically and refetch an uncached Soup entity separately.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2318](https://github.com/macro-inc/macro/pull/2318): previously addressed Command-K viewed times for items outside the recent list.
