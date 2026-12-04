---
pr: 2874
title: "fix(search): anchor In/From filter submenus to their row"
date: 2026-04-24
area: "search"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/unified-filter-dropdown.tsx"
severity: user-facing
source: backfilled
---

# fix(search): anchor In/From filter submenus to their row

[#2874](https://github.com/macro-inc/macro/pull/2874), merged 2026-04-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Eager JSX evaluated the nested `DropdownMenu.Sub`s in the outer `Content`'s context, so Kobalte anchored them to the wrong parent — positioning fell back to the viewport corner and arrow keys skipped them. Wrap in `<Switch>/<Match>` so they instantiate inside the row's `SubContent`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
