---
pr: 7990
title: "fix(filters): keep filter submenus open while the mouse heads into them"
date: 2026-10-13
area: "filters"
crates:
  - "web"
paths:
  - "apps/web/src/components/view-shell/ListDropdowns.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/filter-menu.tsx"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: enriched
---

# fix(filters): keep filter submenus open while the mouse heads into them

[#7990](https://github.com/macro-inc/macro/pull/7990), merged 2026-10-13.

## Symptom

A filter submenu could close as the pointer traveled toward it across neighboring rows,
especially when it opened to the left in Tasks or Home.

## Root cause

Each category's `pointerenter` forced its own submenu open and bypassed Kobalte's
pointer grace.

## Fix

`apps/web/src/features/next-soup/soup-view/filters-bar/filter-menu.tsx` tracks recent
pointer movement and suppresses row switches while it heads toward the open submenu. A
sustained hover on a different row still switches the menu.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/view-shell/ListDropdowns.test.tsx` adds coverage for moving
through neighboring rows toward a submenu.

## Prior art

- [#7848](https://github.com/macro-inc/macro/pull/7848): Also changes pointer grace for filter submenus.
