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
source: backfilled
---

# fix: command k viewed at update old items outside normy cache

[#2329](https://github.com/macro-inc/macro/pull/2329), merged 2026-04-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

there was an issue updating items that weren't in the normy cache because the recently viewed items query required a full soup item type. so we couldn't really do an optimistic update properly cuz we didn't have all that data at write time. im narrowing down the type to make this correct and prevent unnecessary refetches similar to what we do with base history item -- we can expand the picked type as needed later

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
