---
pr: 12741
title: "fix(search): keep the service's results while the channel list loads"
date: 2026-12-01
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/queries/mobile-full-text-search.test.ts"
  - "apps/web/src/features/command/queries/mobile-full-text-search.ts"
  - "apps/web/src/features/next-soup/core/search-operator-filters.test.ts"
  - "apps/web/src/features/next-soup/core/search-operator-filters.ts"
  - "apps/web/src/features/next-soup/queries/embedded-search.test.ts"
  - "apps/web/src/features/next-soup/queries/embedded-search.ts"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.mount.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.tsx"
  - "docs/agent-guide/search.md"
severity: user-facing
source: enriched
---

# fix(search): keep the service's results while the channel list loads

[#12741](https://github.com/macro-inc/macro/pull/12741), merged 2026-12-01.

## Symptom

A channel search could show No results even though the search service returned matching messages.

## Root cause

The client reapplied lookup-based channel, tag, and inbox filtering to server results while those lookups were still loading.

## Fix

Use `searchResultIndexes` to determine the eligible kinds for service results. Keep lookup-based filtering for browsing in unified, embedded, and mobile search.

## How it was found

_not recorded_

## Prevention

`search-operator-filters.test.ts`, `embedded-search.test.ts`, `mobile-full-text-search.test.ts`, and `soup-view-context.mount.test.tsx` cover the different result paths.

## Prior art

- [#12578](https://github.com/macro-inc/macro/pull/12578): Added channel operator handling across search surfaces.
