---
pr: 2951
title: "fix(search): make sort dropdown opaque"
date: 2026-04-29
area: "search"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/sort-dropdown.tsx"
severity: user-facing
source: enriched
---

# fix(search): make sort dropdown opaque

[#2951](https://github.com/macro-inc/macro/pull/2951), merged 2026-04-29.

## Symptom

The Soup sort dropdown had a translucent background.

## Root cause

`SortDropdown` used `bg-surface-0` on its menu content.

## Fix

`js/app/packages/app/component/next-soup/soup-view/filters-bar/sort-dropdown.tsx` uses `bg-menu` on the dropdown content. The background now matches the opaque filter-chip menus.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2932](https://github.com/macro-inc/macro/pull/2932): Applied the same opaque background to the filter-chip menus.
