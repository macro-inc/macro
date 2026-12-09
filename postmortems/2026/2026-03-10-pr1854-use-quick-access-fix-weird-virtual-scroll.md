---
pr: 1854
title: "fix(filters): use quick access, fix weird virtual scroll"
date: 2026-03-10
area: "filters"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/filter-controls.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/filter-primitives.tsx"
severity: user-facing
source: enriched
---

# fix(filters): use quick access, fix weird virtual scroll

[#1854](https://github.com/macro-inc/macro/pull/1854), merged 2026-03-10.

## Symptom

The assignee filter's virtualized options could jump when the active option changed.

## Root cause

In `filter-primitives.tsx`, `VirtualizedListbox` called `scrollToIndex` without nearest alignment.

## Fix

Use nearest alignment for the active option and give the filter popup the full available width. In `filter-controls.tsx`, build assignee options from quick-access people.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1849](https://github.com/macro-inc/macro/pull/1849): Introduced virtualization for the filter combobox list.
