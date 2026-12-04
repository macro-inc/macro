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
source: backfilled
---

# fix(search): put phone Search's operator pills behind the typed search flag

[#12577](https://github.com/macro-inc/macro/pull/12577), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

Phone Search's typed search (the operator pills above its results, operators drawn in its field, and its search tips) shipped without a flag, like the Search view's. This puts it behind `enable-search-operators` too, so with the flag off phone Search works as in the last release. Builds on #12574, which adds the flag and does the same for the Search view; #12574 is merged in, so until it lands this diff shows its commits too.

## Fix

`useTypedSearch()` reads the flag for phone Search.

With the flag off:

- The category pills (`MobileViewsRow`, brought back unchanged from the last release) replace the operator pills and suggestion rows.
- The session keeps its category again (`category`, `setCategory`, saved in its snapshot). Names are searched in it, and Projects offers no full-text search, as before.
- Full text searches the words as typed with the category's filters (`createMobileCategoryFullTextSearch`, the release's search with the same result shape as the typed one).
- The field draws no operators and shows no tips button.

With the flag on, nothing changes: `type:` in the query picks the kind. The full-text row passes the category it shows, so a pill picked before the flag turned on doesn't hold, and full-text results remount when the flag changes, so they never keep the other mode's search.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/mobile/MobileDockRow.test.tsx`
- `apps/web/src/components/app/split-layout/tests/stacked-panes.test.ts`
- `apps/web/src/features/command/mobile/MobileSearchInput.test.tsx`
- `apps/web/src/features/command/mobile/MobileSearchResults.test.tsx`
- `apps/web/src/features/command/mobile/mobileSearchState.test.ts`
- `apps/web/src/features/command/open-command-result.test.ts`
- `apps/web/src/features/next-soup/soup-view/filters-bar/searchbar-input-operators.test.tsx`
- `apps/web/src/features/next-soup/soup-view/filters-bar/soup-filters-bar.test.tsx`
- `apps/web/src/features/next-soup/soup-view/soup-view-context.mount.test.tsx`
- `apps/web/src/features/property/tags/tagNavigation.test.ts`

## Prior art

_not recorded_
