---
pr: 7848
title: "fix(filters): filter menu pointer grace, shift handling for all multi-selects"
date: 2026-10-09
area: "filters"
crates:
  - "web"
paths:
  - "apps/web/src/components/ui/components/Dropdown.tsx"
  - "apps/web/src/components/ui/utils/selectionDismissal.test.ts"
  - "apps/web/src/components/ui/utils/selectionDismissal.ts"
  - "apps/web/src/components/view-shell/ListDropdowns.test.tsx"
  - "apps/web/src/components/view-shell/ListDropdowns.tsx"
  - "apps/web/src/features/calendar-view/components/CalendarPeopleFilterSubmenu.tsx"
  - "apps/web/src/features/calendar-view/components/CalendarSearchFilters.tsx"
  - "apps/web/src/features/database/components/database-view-filters.tsx"
  - "apps/web/src/features/drive-view/filters/use-drive-filters.test.tsx"
  - "apps/web/src/features/drive-view/filters/use-drive-filters.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/consolidated-filter-chip.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/filter-menu.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/searchable-multi-select.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/unified-filter-dropdown.tsx"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: enriched
---

# fix(filters): filter menu pointer grace, shift handling for all multi-selects

[#7848](https://github.com/macro-inc/macro/pull/7848), merged 2026-10-09.

## Symptom

Multi-select filter menus could close while a user was trying to add multiple selections with Shift.

## Root cause

_not recorded_

## Fix

`Dropdown.tsx` adds a Shift-aware dismissal policy backed by `selectionDismissal.ts`. Shared filter submenus apply it to multi-select items while single-select items still close on selection. The filter menu changes also address submenu pointer grace.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/ui/utils/selectionDismissal.test.ts` covers modifier tracking, and `components/view-shell/ListDropdowns.test.tsx` covers shared menu interactions.

## Prior art

None found.
