---
pr: 5056
title: "fix(quick-access): not able to get item from quick access because of pagination"
date: 2026-07-21
area: "quick-access"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/context/quickAccess/GraphqlQuickAccessSource.tsx"
  - "apps/web/src/lib/core/context/quickAccess/record-selection-list.test.ts"
  - "apps/web/src/lib/core/context/quickAccess/record-selection-list.ts"
severity: user-facing
source: backfilled
---

# fix(quick-access): not able to get item from quick access because of pagination

[#5056](https://github.com/macro-inc/macro/pull/5056), merged 2026-07-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Since we are already loading all the items from the cache, we don't actually need this fake pagination as it causes issues for places that expect to get data from quick-access but aren't able to like for the property dropdown that was trying to get contacts from quick access

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/context/quickAccess/record-selection-list.test.ts`

## Prior art

_not recorded_
