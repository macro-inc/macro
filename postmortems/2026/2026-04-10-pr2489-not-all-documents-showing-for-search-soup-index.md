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
source: backfilled
---

# fix(search): not all documents showing for search soup index

[#2489](https://github.com/macro-inc/macro/pull/2489), merged 2026-04-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

changing to document-or-file to handle file search, also bumping version so people get updates

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `js/app/packages/core/util/dateSearch/useDateSearch.test.ts`

## Prior art

_not recorded_
