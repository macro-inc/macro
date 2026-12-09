---
pr: 1849
title: "fix(soup): virtualize combobox filter list"
date: 2026-03-09
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/filter-controls.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/filter-primitives.tsx"
severity: user-facing
source: enriched
---

# fix(soup): virtualize combobox filter list

[#1849](https://github.com/macro-inc/macro/pull/1849), merged 2026-03-09.

## Symptom

_not recorded_

## Root cause

`FilterCombobox` in `filter-primitives.tsx` rendered option lists without virtualization.

## Fix

Add a virtualized rendering path using `virtua` and enable it for Assignee, Folder, and From Sender in `filter-controls.tsx`. The virtualizer mounts only a window of options.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
