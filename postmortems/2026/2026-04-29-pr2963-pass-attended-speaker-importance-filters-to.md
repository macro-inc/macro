---
pr: 2963
title: "fix(search): pass attended/speaker/importance filters to search service"
date: 2026-04-29
area: "search"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/create-search-state.ts"
severity: user-facing
source: enriched
---

# fix(search): pass attended/speaker/importance filters to search service

[#2963](https://github.com/macro-inc/macro/pull/2963), merged 2026-04-29.

## Symptom

The search-service query ignored the email importance, call speaker, and call attendance filter chips.

## Root cause

`filterDataToQueryFilters` in `create-search-state.ts` did not serialize those fields in the `EntityFilters` body.

## Fix

The conversion includes email importance, speaker IDs, and attendance. Its filter-group guards also create the corresponding group when one of those fields is the only active filter.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
