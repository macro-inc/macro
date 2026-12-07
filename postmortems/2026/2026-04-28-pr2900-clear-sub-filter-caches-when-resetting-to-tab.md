---
pr: 2900
title: "fix(search): clear sub-filter caches when resetting to tab defaults"
date: 2026-04-28
area: "search"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/use-filter-refinements.tsx"
severity: user-facing
source: enriched
---

# fix(search): clear sub-filter caches when resetting to tab defaults

[#2900](https://github.com/macro-inc/macro/pull/2900), merged 2026-04-28.

## Symptom

After clearing Soup search filters, applying a new From filter could bring back a previously cleared In filter.

## Root cause

`resetToTabDefaults` reset `queryFilters` but left cached settings for channels, calls, and emails in local storage. Re-enabling the channel index restored the cached `channel_ids`.

## Fix

`js/app/packages/app/component/next-soup/soup-view/filters-bar/use-filter-refinements.tsx` clears all three sub-filter caches for the current content ID within the reset batch. A later index change starts from empty cached sub-filters.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
