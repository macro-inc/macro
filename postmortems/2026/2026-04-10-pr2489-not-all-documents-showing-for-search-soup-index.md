---
pr: 2489
title: "fix(search): not all documents showing for search soup index"
date: 2026-04-10
area: "search"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/search-filter-controls.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/core/util/dateSearch/useDateSearch.test.ts"
severity: user-facing
source: enriched
---

# fix(search): not all documents showing for search soup index

[#2489](https://github.com/macro-inc/macro/pull/2489), merged 2026-04-10.

## Symptom

The Documents index in Soup search omitted files.

## Root cause

`INDEX_OPTIONS` in `search-filter-controls.tsx` selected the `document` index, and `soup-view.tsx` restored previously persisted search filters.

## Fix

`search-filter-controls.tsx` selects `document-or-file` for Documents. `soup-view.tsx` bumps the persisted state version and restores default query filters for stale state.

## How it was found

_not recorded_

## Prevention

`js/app/packages/core/util/dateSearch/useDateSearch.test.ts` separately pins the clock for time parsing tests.

## Prior art

None found.
