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
source: backfilled
---

# fix(filters): keep filter submenus open while the mouse heads into them

[#7990](https://github.com/macro-inc/macro/pull/7990), merged 2026-10-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`createFilterSubmenuHover` in `filter-menu.tsx` keeps the last four mouse positions. One window `pointermove` listener does this, reference-counted across mounted filter submenus. "Heading into" means the vector from the oldest to the newest position falls inside the cone from the oldest position to the submenu's near edge, padded 16 px. The newest sample must also be under 100 ms old. This replaces Kobalte's grace polygon, which is fixed where the mouse left the trigger and expires 300 ms later.

In an in-page pointer replay on dev, a 400 ms diagonal path to the bottom of the left-opening Status submenu lost it on main and on a version with only the override removed. With this change it holds. The existing 250 ms padding grace and the immediate close on an explicit category switch (click, keyboard, or rest) are unchanged.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/view-shell/ListDropdowns.test.tsx`

## Prior art

_not recorded_
