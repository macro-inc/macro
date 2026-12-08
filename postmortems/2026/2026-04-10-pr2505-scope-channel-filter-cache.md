---
pr: 2505
title: "fix(search): scope channel filter cache"
date: 2026-04-10
area: "search"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/search-filter-controls.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-cache-key.ts"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: enriched
---

# fix(search): scope channel filter cache

[#2505](https://github.com/macro-inc/macro/pull/2505), merged 2026-04-10.

## Symptom

Duplicate splits of the same Soup search shared cached channel and sender filters.

## Root cause

The cache functions in `search-filter-controls.tsx` keyed storage by content ID and did not check whether multiple instances of the view shared that ID.

## Fix

The controls reuse `activeSoupViewCounts` from `soup-view-cache-key.ts` and skip cache reads and writes when the count exceeds one. Storage writes are best effort so quota or security errors do not interrupt filter updates.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
