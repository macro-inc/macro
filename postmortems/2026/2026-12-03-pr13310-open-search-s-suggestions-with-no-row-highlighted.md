---
pr: 13310
title: "fix(search): open Search's suggestions with no row highlighted"
date: 2026-12-03
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/filters-bar/searchbar-input-keys.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "docs/agent-guide/search.md"
severity: user-facing
source: enriched
---

# fix(search): open Search's suggestions with no row highlighted

[#13310](https://github.com/macro-inc/macro/pull/13310), merged 2026-12-03.

## Symptom

Reopening Search suggestions for text seen before could highlight an old selection and let Enter or Tab take it immediately.

## Root cause

The search bar keyed its highlighted row by text, so a later edit with the same text inherited it.

## Fix

`soup-view-search-bar.tsx` scopes the highlight to the current edit and clears it on focus transitions. The menu opens without a selection until keyboard navigation changes it.

## How it was found

_not recorded_

## Prevention

`searchbar-input-keys.test.tsx` covers opening suggestions without a highlighted row.

## Prior art

- [#12591](https://github.com/macro-inc/macro/pull/12591): Added keyboard handling for open search suggestions.
