---
pr: 12763
title: "fix(search): list calendar events for type:calendar alone"
date: 2026-12-01
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/core/search-operator-filters.test.ts"
  - "apps/web/src/features/next-soup/core/search-operator-filters.ts"
  - "apps/web/src/features/next-soup/core/search-query.test.ts"
  - "apps/web/src/features/next-soup/core/search-query.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: enriched
---

# fix(search): list calendar events for type:calendar alone

[#12763](https://github.com/macro-inc/macro/pull/12763), merged 2026-12-01.

## Symptom

Searching for Calendar alone could show no results even though events existed.

## Root cause

Feed compilation excluded calendar events when no event ID was supplied, and the Calendar type's seed did not override that exclusion.

## Fix

`search-operator-filters.ts` tracks when type selection explicitly includes Calendar and keeps that target open in the feed query. The search query tests distinguish the type-only and other filter cases.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/next-soup/core/search-operator-filters.test.ts` and `search-query.test.ts` cover type-only Calendar queries.

## Prior art

None found.
