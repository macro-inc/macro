---
pr: 12237
title: "fix(search): list a channel's items for in:# with no other words"
date: 2026-11-25
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/core/search-operator-filters.test.ts"
  - "apps/web/src/features/next-soup/core/search-operator-filters.ts"
  - "apps/web/src/features/next-soup/core/search-query.ts"
severity: user-facing
source: enriched
---

# fix(search): list a channel's items for in:# with no other words

[#12237](https://github.com/macro-inc/macro/pull/12237), merged 2026-11-25.

## Symptom

Searching with only a channel In operator could show no rows even when the channel existed.

## Root cause

`searchOperatorQuery` fell back to all kinds for a multi-kind operator set. Unrelated kinds filled the feed page and were then discarded by the view.

## Fix

Combine the allowed kind filters with `searchIndexesFilters` in the Soup search compiler. Use the narrowed kind set for the feed and search requests.

## How it was found

_not recorded_

## Prevention

Cover operator-only scoping in `apps/web/src/features/next-soup/core/search-operator-filters.test.ts`.

## Prior art

None found.
