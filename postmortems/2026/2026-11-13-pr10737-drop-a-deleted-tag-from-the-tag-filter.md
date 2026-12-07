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
source: enriched
---

# fix(search): drop a deleted tag from the tag filter

[#10737](https://github.com/macro-inc/macro/pull/10737), merged 2026-11-13.

## Symptom

Deleting a selected tag could leave its raw ID on a Search chip and an empty result list.

## Root cause

`tag-filter-state.tsx` persisted the selected option ID without reconciling it against a current tag list.

## Fix

The tag filter drops missing options from the user's own sets once a fetch after selection confirms they are gone. It refetches stale lists first and keeps any surviving selections.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/next-soup/soup-view/filters-bar/tag-filter-state.test.ts` checks removal of confirmed deletions and return to the unfiltered state.

## Prior art

None found.
