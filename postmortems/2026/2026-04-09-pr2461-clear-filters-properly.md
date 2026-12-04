---
pr: 2461
title: "fix(search): clear filters properly"
date: 2026-04-09
area: "search"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/search-filter-controls.tsx"
severity: user-facing
source: backfilled
---

# fix(search): clear filters properly

[#2461](https://github.com/macro-inc/macro/pull/2461), merged 2026-04-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

if you have in/from channel filters in search and then you switch indices, the previous method for keeping state around would cause the channel filters to become empty -- not excluded. this would cause pagination issues because you'd be fetching soup for channels/documents but filtering to documents only. this will fix things if you navigate away and then back as a user. channel filter persistence can come later but it will be separated out

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
