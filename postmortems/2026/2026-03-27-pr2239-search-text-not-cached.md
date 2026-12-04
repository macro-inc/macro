---
pr: 2239
title: "fix(soup): search text not cached"
date: 2026-03-27
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: enriched
---

# fix(soup): search text not cached

[#2239](https://github.com/macro-inc/macro/pull/2239), merged 2026-03-27.

## Symptom

Returning to the Soup list could lose the prior search text.

## Root cause

`listStateCache` in `js/app/packages/app/component/next-soup/soup-view/soup-view.tsx` omitted the search text from the saved list state.

## Fix

`SoupViewList` stores `searchText()` with the other state fields. It restores the value with `setSearchText` when rehydrating the cached entry.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1415](https://github.com/macro-inc/macro/pull/1415): Added scroll and view state restoration to the same Soup list.
