---
pr: 2739
title: "fix(search): only hint @mention in sidebar search placeholder"
date: 2026-04-21
area: "search"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/soup-filters-bar.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
severity: user-facing
source: backfilled
---

# fix(search): only hint @mention in sidebar search placeholder

[#2739](https://github.com/macro-inc/macro/pull/2739), merged 2026-04-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- #2730 changed the SoupSearchbar placeholder to "Search, @mention contacts", which leaked the hint into the filled/narrow-expanded search bars in every soup view.
- Gate the hint behind an optional placeholder prop and only pass it from the sidebar search list view (SoupFiltersBar's isComponentListView('search') branch). Other call sites fall back to "Search".

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
