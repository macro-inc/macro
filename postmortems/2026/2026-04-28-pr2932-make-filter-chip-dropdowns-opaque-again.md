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
source: backfilled
---

# fix(search): make filter chip dropdowns opaque again

[#2932](https://github.com/macro-inc/macro/pull/2932), merged 2026-04-28.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`bg-surface-0` stopped resolving to a color after the layers utility refactor (#2923), so chip + searchable-multi-select dropdowns went transparent — the highlighted row's accent outline bled through and made the menu look mis-z-indexed. Switching to `bg-menu` matches the other dropdowns and restores opacity.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
