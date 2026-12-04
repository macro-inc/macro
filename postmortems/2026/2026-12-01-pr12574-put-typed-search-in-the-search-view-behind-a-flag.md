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
source: backfilled
---

# fix(search): put typed search in the Search view behind a flag

[#12574](https://github.com/macro-inc/macro/pull/12574), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

Typed search in the Search view (operators such as `type:`, `from:` and `in:#` typed into the field, their highlighting, suggestions and search tips) isn't ready for everyone, and none of it was behind a flag, so the next release would ship it to every user. This puts the Search view behind the PostHog flag `enable-search-operators`, whose only release condition is the Experimental Features cohort. Phone Search's operator pills follow in a separate PR.

## Fix

One flag, `enableSearchOperators` (`default: onInDev`, `VITE_ENABLE_SEARCH_OPERATORS` overrides it), read once by the Search view's state as `typedSearch` and by the openers at the moment they open Search.

```
flag on   field reads operators -> filters come from the text   (main today)
flag off  field is plain text   -> filters come from the filter row (last release)
```

With the flag off:

- The desktop header shows the facet filter row again (`SearchFiltersRow`, with its F shortcut), and the touch Search view its filter drawer (`MobileSearchFilterDrawer`). Both come back unchanged from the last release, with the facet components they use (`search-facets`, `search-facet-chip`, `search-filters-state`).
- The field draws no operators and offers no suggestions, and the title shows the documentation button instead of the search tips.
- `soup-view-context` doesn't parse the field, so its text goes to the search service as typed, minus words included, as before. Search restores the filters it had, and a tag click filters by the tag.
- A tag opens Search on its filter (`buildTaggedItemsSplitContent`), and a Command K category opens Search on that category's filters (`getCategorySearchFilters`, brought back), instead of writing `tag:` or `type:` into the field.

With the flag on, nothing changes.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/command/open-command-result.test.ts`
- `apps/web/src/features/next-soup/soup-view/filters-bar/searchbar-input-operators.test.tsx`
- `apps/web/src/features/next-soup/soup-view/filters-bar/soup-filters-bar.test.tsx`
- `apps/web/src/features/next-soup/soup-view/soup-view-context.mount.test.tsx`
- `apps/web/src/features/property/tags/tagNavigation.test.ts`

## Prior art

_not recorded_
