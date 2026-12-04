---
pr: 10737
title: "fix(search): drop a deleted tag from the tag filter"
date: 2026-11-13
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/filters-bar/tag-filter-state.test.ts"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/tag-filter-state.tsx"
severity: user-facing
source: backfilled
---

# fix(search): drop a deleted tag from the tag filter

[#10737](https://github.com/macro-inc/macro/pull/10737), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Deleting a tag that was selected in a tag filter left its option id in the stored filter, so the Search chip showed the raw id and the query still asked for the deleted tag and listed nothing. The soup view's tag filter now drops a selected tag once it is confirmed deleted: the other selected tags stay, and with none left the filter returns to "Any tag". This covers every surface that shares that filter state (Search, its mobile drawer, and the list filter chip), whether the tag was deleted in the same tab, another tab, or by a teammate.

Missing from the cached tag list is not treated as deleted on its own. Only tags of the caller's own sets are judged, so a filter opened from a tag mention of someone else's tag is left alone, and a tag is dropped only when a list fetched after it was selected in the view lacks it; an older list is refetched once first, so a tag a teammate just created survives.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/soup-view/filters-bar/tag-filter-state.test.ts`

## Prior art

_not recorded_
