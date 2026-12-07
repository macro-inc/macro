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
source: enriched
---

# fix(quick-access): not able to get item from quick access because of pagination

[#5056](https://github.com/macro-inc/macro/pull/5056), merged 2026-07-21.

## Symptom

The property dropdown could not find some contacts through Quick Access even though their records were cached.

## Root cause

The record selection list exposed only a local page of already loaded items.

## Fix

The quick-access source removes its page size, and `record-selection-list.ts` exposes the complete filtered result set. The list reports no more pages.

## How it was found

_not recorded_

## Prevention

`record-selection-list.test.ts` updates the filtering, sorting, search, and count assertions for the unpaginated list.

## Prior art

None found.
