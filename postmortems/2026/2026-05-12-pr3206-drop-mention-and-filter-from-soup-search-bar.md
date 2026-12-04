---
pr: 3206
title: "fix(soup): drop mention AND filter from soup search bar"
date: 2026-05-12
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/create-search-state.ts"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-context.tsx"
severity: user-facing
source: enriched
---

# fix(soup): drop mention AND filter from soup search bar

[#3206](https://github.com/macro-inc/macro/pull/3206), merged 2026-05-12.

## Symptom

Searching Soup with a user mention pill omitted messages containing the same text in plain text or in a link.

## Root cause

`createSearchState` combined the editor's text conversion with a channel mention filter. The extra predicate required a matching structured mention even when the text matched.

## Fix

`create-search-state.ts` stops adding editor mention IDs to the channel filters. `soup-view-search-bar.tsx` and `soup-view-context.tsx` remove the redundant mention state, so the pill contributes through the text query.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
