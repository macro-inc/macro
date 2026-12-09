---
pr: 2991
title: "fix(search): selected-first sort + empty-selection + focus restore for In/From filters"
date: 2026-04-30
area: "search"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/searchable-multi-select.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/use-filter-refinements.tsx"
  - "js/app/packages/core/component/Properties/component/modal/shared/PropertyEntitySelector.tsx"
  - "js/app/packages/core/util/useSelectedFirst.ts"
severity: user-facing
source: enriched
---

# fix(search): selected-first sort + empty-selection + focus restore for In/From filters

[#2991](https://github.com/macro-inc/macro/pull/2991), merged 2026-04-30.

## Symptom

Soup's In and From menus did not pin selected items on open. Clearing the selection could close the popup and leave list navigation without focus.

## Root cause

The search filter menus lacked the selected-first ordering used by the property selector and did not restore split focus on close.

## Fix

`searchable-multi-select.tsx` uses the shared `js/app/packages/core/util/useSelectedFirst.ts` hook, also adopted by `PropertyEntitySelector.tsx`. The filter menus allow empty selections, and `use-filter-refinements.tsx` queues focus back to the split panel when the popup closes.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2643](https://github.com/macro-inc/macro/pull/2643): Earlier keyboard navigation work for the same In and From submenus.
