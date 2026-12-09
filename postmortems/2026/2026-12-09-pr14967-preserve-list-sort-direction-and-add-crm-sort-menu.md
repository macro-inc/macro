---
pr: 14967
title: "fix(crm): preserve list sort direction and add CRM sort menu"
date: 2026-12-09
area: "crm"
crates: []
paths:
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/context/view-commands.ts"
  - "apps/web/src/features/crm/context/workspace-context.tsx"
  - "apps/web/src/features/crm/core/saved-view.ts"
  - "apps/web/src/features/crm/primitives/apply-view.test.ts"
  - "apps/web/src/features/crm/views/apply-view.ts"
  - "apps/web/src/features/crm/views/crm-workspace.tsx"
  - "apps/web/src/features/crm/views/saved-views-menu.tsx"
  - "apps/web/src/features/crm/workspace-adapter.test.ts"
  - "apps/web/src/features/crm/workspace-adapter.tsx"
  - "apps/web/src/features/next-soup/create-sort-state.test.ts"
  - "apps/web/src/features/next-soup/create-sort-state.ts"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/mobile-filter-drawer.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/sort-dropdown.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/soup-view-context-sort.tsx"
  - "apps/web/src/features/next-soup/soup-view/sort-options.test.ts"
  - "apps/web/src/features/next-soup/soup-view/sort-options.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
  - "apps/web/tests/functional/crm-list-sort.spec.ts"
  - "apps/web/tests/functional/crm-list-sort/fixture.tsx"
  - "apps/web/tests/functional/crm-list-sort/index.html"
  - "apps/web/tests/functional/vite.config.ts"
severity: user-facing
source: written
---

# fix(crm): preserve list sort direction and add CRM sort menu

[#14967](https://github.com/macro-inc/macro/pull/14967).

## Symptom

Sorting the Companies list Z to A reverted to A to Z after reloading the page or after saving and reapplying a view (MACRO-8780). Separately, narrowing a desktop Companies or People pane hid the column headers while no header Sort menu rendered, leaving no desktop way to change the sort (MACRO-8781).

## Root cause

Shared list-view sort persistence in `soup-view.tsx`, CRM `workspace-adapter.tsx`, and `saved-views-menu.tsx` serialized only sort IDs (`soup.sort.active().map((s) => s.id)`), dropping `reversed: true`, and `createSortState.setAll` only accepted plain IDs and always reset `reversed` to `false`. For the narrow pane, `SoupViewContextSort` had no `<Match>` for `companies`, `SortDropdown` ignored `option.reversed`, and `CrmWorkspaceView` did not mount `SoupViewContextSort` on the People tab and collapsed `viewOptions` first on narrow panes.

## Fix

Extended `createSortState` with `SavedSortEntry<TId>` (`TId | { id: TId; reversed?: boolean }`), direction-preserving `setAll`, and `serialize()` (still accepting legacy ids-only arrays), and switched `SoupView`, CRM `workspace-adapter.tsx`, `saved-views-menu.tsx`, and `isCrmViewConfig` to use it. Added `companies` (Companies and People) to `SoupViewContextSort`, taught `SortDropdown` to match and apply `option.reversed` using shared helpers with `MobileFilterDrawer`, mounted `SoupViewContextSort` on both Companies and People headers, and moved `viewOptions` after label/title collapse in `HEADER_COLLAPSE_ORDER`.

## How it was found

Reproduced while investigating list sorting reports on dev (MACRO-8780, MACRO-8781).

## Prevention

Added unit tests in `create-sort-state.test.ts`, `sort-options.test.ts`, `workspace-adapter.test.ts`, and `apply-view.test.ts` covering direction save/restore, legacy ids-only reads, malformed/prototype inputs, and reversed option matching, plus a Playwright functional suite in `apps/web/tests/functional/crm-list-sort.spec.ts` covering narrow Companies/People panes, reloads, and saved views.

## Prior art

- [#3266](https://github.com/macro-inc/macro/pull/3266) `postmortems/2026/2026-05-14-pr3266-add-single-click-header-logic.md`: Added `reversed` tracking and `flip` to `create-sort-state.ts`, but left preference persistence saving IDs only.
- [#12667](https://github.com/macro-inc/macro/pull/12667): Preserved list sort across sidebar navigation between Companies and People while explicitly noting reload direction persistence was still missing.
