---
pr: 2900
title: "fix(search): clear sub-filter caches when resetting to tab defaults"
date: 2026-04-28
area: "search"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/use-filter-refinements.tsx"
severity: user-facing
source: backfilled
---

# fix(search): clear sub-filter caches when resetting to tab defaults

[#2900](https://github.com/macro-inc/macro/pull/2900), merged 2026-04-28.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The Clear button reset `queryFilters` but left the channel/call/email sub-filter caches in localStorage. Adding a new `from:` filter calls `changeIndex('channels')` (since the index was deactivated by Clear), which restores the cached `channel_ids` from localStorage — so the previously-cleared `in:` filter reappears.

Fix: clear all three sub-filter caches in `resetToTabDefaults`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
