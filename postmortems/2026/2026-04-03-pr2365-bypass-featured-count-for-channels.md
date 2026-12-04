---
pr: 2365
title: "fix(search): bypass featured count for channels"
date: 2026-04-03
area: "search"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/create-search-state.ts"
severity: user-facing
source: enriched
---

# fix(search): bypass featured count for channels

[#2365](https://github.com/macro-inc/macro/pull/2365), merged 2026-04-03.

## Symptom

Channel name matches beyond the featured results limit were absent from search.

## Root cause

The featured-results calculation in `create-search-state.ts` sliced the entire local result set. Channel name search relied on those local results.

## Fix

Separate channel matches from other results. Return every matching channel and apply `FEATURED_COUNT` only to the remaining entities.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
