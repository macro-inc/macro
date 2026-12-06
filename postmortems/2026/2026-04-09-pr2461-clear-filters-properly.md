---
pr: 2461
title: "fix(search): clear filters properly"
date: 2026-04-09
area: "search"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/search-filter-controls.tsx"
severity: user-facing
source: enriched
---

# fix(search): clear filters properly

[#2461](https://github.com/macro-inc/macro/pull/2461), merged 2026-04-09.

## Symptom

Switching search indices after setting channel or sender filters caused pagination problems.

## Root cause

In `search-filter-controls.tsx`, `SearchIndexFilter` carried prior channel subfilters into the new query, including an empty `channel_filters` object. The server could fetch channels and documents while the client displayed documents alone.

## Fix

Remove the saved channel and sender subfilter merge when selecting or clearing an index. Use the selected index's own filter configuration.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
