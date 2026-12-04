---
pr: 12574
title: "fix(search): put typed search in the Search view behind a flag"
date: 2026-12-01
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/category-search-filters.ts"
  - "apps/web/src/features/command/open-command-result.test.ts"
  - "apps/web/src/features/command/open-command-result.ts"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/search/mobile-search-filter-drawer.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/search/search-facet-chip.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/search/search-facets.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/search/search-filters-row.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/search/search-filters-state.ts"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/searchbar-input-operators.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/soup-filters-bar.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/soup-filters-bar.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.mount.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view-tabs.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
  - "apps/web/src/features/property/tags/tagNavigation.test.ts"
  - "apps/web/src/features/property/tags/tagNavigation.ts"
  - "apps/web/src/lib/core/constant/featureFlags.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: enriched
---

# fix(search): put typed search in the Search view behind a flag

[#12574](https://github.com/macro-inc/macro/pull/12574), merged 2026-12-01.

## Symptom

Search operator UI was visible without a rollout gate in the Search view.

## Root cause

The view and navigation openers unconditionally used the typed-operator path.

## Fix

Add `enableSearchOperators` and use it for Search state and its openers. When off, expose plain text and facet controls, including the touch filter drawer and category filters.

## How it was found

_not recorded_

## Prevention

Add flag-path coverage in `open-command-result.test.ts`, `searchbar-input-operators.test.tsx` and `soup-view-context.mount.test.tsx`.

## Prior art

None found.
