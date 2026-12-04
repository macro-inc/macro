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
source: backfilled
---

# fix(search): selected-first sort + empty-selection + focus restore for In/From filters

[#2991](https://github.com/macro-inc/macro/pull/2991), merged 2026-04-30.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Match the In/From search filter menus to the task assignee menu: selected items pin to the top on (re)open, empty selection is allowed without the menu closing, and closing the popup with no selection restores focus to the split so j/k keep working. Sort logic extracted to a shared `useSelectedFirst` hook used by both menus.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
