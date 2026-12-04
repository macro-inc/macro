---
pr: 2963
title: "fix(search): pass attended/speaker/importance filters to search service"
date: 2026-04-29
area: "search"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/create-search-state.ts"
severity: user-facing
source: backfilled
---

# fix(search): pass attended/speaker/importance filters to search service

[#2963](https://github.com/macro-inc/macro/pull/2963), merged 2026-04-29.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`filterDataToQueryFilters` dropped `emailImportance`, `callSpeakerId`, and `callAttended` when translating the query store into the search-service `EntityFilters` body, so those chips set state but never reached the backend. Verified in the browser that `/search` now sends `call_filters.attended` (and the soup AST path already honored it).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
