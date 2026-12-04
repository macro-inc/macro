---
pr: 3035
title: "fix(search): move search bar into header and drop view title"
date: 2026-05-04
area: "search"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/soup-filters-bar.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: enriched
---

# fix(search): move search bar into header and drop view title

[#3035](https://github.com/macro-inc/macro/pull/3035), merged 2026-05-04.

## Symptom

The search view used a separate row for the input while the header still contained the Search title, tabs, and create button.

## Root cause

The search-view branch in `soup-filters-bar.tsx` owned the input, and `soup-view.tsx` shared the normal list header.

## Fix

Move the search input into the split header. Omit the title, tabs, and create button from the search view to recover the extra row.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
