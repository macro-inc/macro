---
pr: 4757
title: "fix(soup): consume cmd+f in search bar instead of triggering browser find"
date: 2026-07-13
area: "soup"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
severity: user-facing
source: backfilled
---

# fix(soup): consume cmd+f in search bar instead of triggering browser find

[#4757](https://github.com/macro-inc/macro/pull/4757), merged 2026-07-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The soup/email search bar's `cmd+f` handler lacked `runWithInputFocused`, so pressing cmd+f while already focused in the search bar was skipped and fell through to the browser's native find. Adds `runWithInputFocused: true` so the event is consumed (and re-selects the query on cmd+f).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
