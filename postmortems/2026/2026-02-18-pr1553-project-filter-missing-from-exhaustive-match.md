---
pr: 1553
title: "fix(soup): project filter missing from exhaustive match"
date: 2026-02-18
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/create-search-state.ts"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: enriched
---

# fix(soup): project filter missing from exhaustive match

[#1553](https://github.com/macro-inc/macro/pull/1553), merged 2026-02-18.

## Symptom

Soup could restore the wrong state when returning from a project.

## Root cause

`SoupViewList` shared state persistence and restoration with project lists, and `createSearchState` had an exhaustive filter match that omitted the project filter.

## Fix

`soup-view.tsx` skips saving and restoring Soup state for project lists. `create-search-state.ts` uses a no-op fallback for filters with no search-specific handling.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1415](https://github.com/macro-inc/macro/pull/1415): added the Soup scroll and state restoration changed here.
