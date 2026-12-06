---
pr: 2932
title: "fix(search): make filter chip dropdowns opaque again"
date: 2026-04-28
area: "search"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/active-filter-chips.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/searchable-multi-select.tsx"
severity: user-facing
source: enriched
---

# fix(search): make filter chip dropdowns opaque again

[#2932](https://github.com/macro-inc/macro/pull/2932), merged 2026-04-28.

## Symptom

Filter chips and searchable multi-select dropdowns became transparent, letting row outlines show through.

## Root cause

The dropdowns used `bg-surface-0`, which stopped resolving to a color after the layers utility change.

## Fix

In `active-filter-chips.tsx` and `searchable-multi-select.tsx`, the class changes to `bg-menu`. That applies the opaque background shared by other menus.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2923](https://github.com/macro-inc/macro/pull/2923): The layers utility refactor changed the background class these dropdowns were using.
