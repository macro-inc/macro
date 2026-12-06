---
pr: 12577
title: "fix(search): put phone Search's operator pills behind the typed search flag"
date: 2026-12-01
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/mobile/MobileDockRow.test.tsx"
  - "apps/web/src/components/app/mobile/MobileViewsRow.tsx"
  - "apps/web/src/components/app/split-layout/tests/stacked-panes.test.ts"
  - "apps/web/src/features/command/category-search-filters.ts"
  - "apps/web/src/features/command/mobile/MobileSearchInput.test.tsx"
  - "apps/web/src/features/command/mobile/MobileSearchInput.tsx"
  - "apps/web/src/features/command/mobile/MobileSearchResults.test.tsx"
  - "apps/web/src/features/command/mobile/MobileSearchResults.tsx"
  - "apps/web/src/features/command/mobile/mobileSearchState.test.ts"
  - "apps/web/src/features/command/mobile/mobileSearchState.ts"
  - "apps/web/src/features/command/mobile/use-typed-search.ts"
  - "apps/web/src/features/command/open-command-result.test.ts"
  - "apps/web/src/features/command/open-command-result.ts"
  - "apps/web/src/features/command/queries/mobile-full-text-search.ts"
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

# fix(search): put phone Search's operator pills behind the typed search flag

[#12577](https://github.com/macro-inc/macro/pull/12577), merged 2026-12-01.

## Symptom

Phone Search showed operator pills and typed-search help even when search operators were disabled.

## Root cause

The mobile search flow did not consult the operator feature flag when choosing its UI and query behavior.

## Fix

`useTypedSearch` gates the operator controls. With the flag off, `MobileViewsRow` and the mobile search session restore category-based search.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/command/mobile/MobileSearchInput.test.tsx` and `MobileSearchResults.test.tsx` cover flag-dependent behavior.

## Prior art

None found.
