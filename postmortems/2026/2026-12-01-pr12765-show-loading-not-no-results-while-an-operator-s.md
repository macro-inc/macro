---
pr: 12765
title: "fix(search): show loading, not No results, while an operator's names load"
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
  - "apps/web/src/features/next-soup/soup-view/filters-bar/tag-filter-state.tsx"
  - "apps/web/src/features/next-soup/soup-view/search-operator-lookup.test.ts"
  - "apps/web/src/features/next-soup/soup-view/search-operator-lookup.ts"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.mount.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.tsx"
  - "docs/agent-guide/search.md"
severity: user-facing
source: enriched
---

# fix(search): show loading, not No results, while an operator's names load

[#12765](https://github.com/macro-inc/macro/pull/12765), merged 2026-12-01.

## Symptom

An operator-only search could show No results while the named channel, tag, or inbox was still loading.

## Root cause

The operator resolver treated an unloaded lookup as a completed lookup with no matching name.

## Fix

`search-operator-filters.ts` reports when required names are pending. Embedded and mobile full-text search wait for those names before running the browse query and showing an empty state.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/next-soup/core/search-operator-filters.test.ts` and the mobile and embedded search tests cover pending name lookups.

## Prior art

None found.
