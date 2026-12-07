---
pr: 13812
title: "fix(drive): put the filter buttons back on the second row with the app's filter menus"
date: 2026-12-04
area: "drive"
crates:
  - "web"
paths:
  - "apps/web/src/components/view-shell/ListDropdowns.tsx"
  - "apps/web/src/components/view-shell/index.ts"
  - "apps/web/src/features/drive-view/AGENTS.md"
  - "apps/web/src/features/drive-view/browser-test/drive-redesign.browser.e2e.ts"
  - "apps/web/src/features/drive-view/views/redesign/drive-filter-bar.tsx"
  - "apps/web/src/features/drive-view/views/redesign/drive-redesign-header.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/filter-menu.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/searchable-multi-select.tsx"
  - "apps/web/src/lib/i18n/locales/en/drive.ts"
  - "docs/agent-guide/files.md"
  - "postmortems/2026/2026-12-04-pr13812-drive-filter-buttons-back-on-the-second-row.md"
severity: user-facing
source: written
---

# fix(drive): put the filter buttons back on the second row with the app's filter menus

[#13812](https://github.com/macro-inc/macro/pull/13812), merged 2026-12-04.

## Symptom

In the redesigned desktop Drive, the second row's filter buttons (Type,
People, Modified, Source, Tags) were gone: every filter sat behind one Filter
menu beside Ask AI, so a filter took two clicks and the set filters were not
visible at a glance.

## Root cause

#13560 answered a review asking why the row's filter dropdowns were hand-built
(the Tags menu grew as wide as its longest tag) by replacing the whole row with
the shared `ListFilterDropdown`. The request was to keep a button per filter
and reuse the existing menu parts inside each one; the change reused the parts
by reusing the container, which only exists as one menu with submenus.

## Fix

The row has one button per filter group again, beside Ask AI. Each opens the
menu the shared filter menu shows for that group, without the submenu level:
Type, Modified and Source draw Soup's `FilterOptionList` (now exported from
`filter-menu.tsx`, which `FilterSubmenu` renders too), and People and Tags draw
`SearchableMultiSelectInline`, whose list is a fixed 260px with truncated
names. A set filter turns its button into a pill with a remove button; Clear
all follows the buttons. The touch filter strip is unchanged.

## How it was found

User review of the merged redesign.

## Prevention

`drive-redesign.browser.e2e.ts` checks that every filter is its own button on
Ask AI's row and that no single filter menu exists, opens each button's menu
by mouse and keyboard, and bounds the Tags menu and pill with a long tag name.
The drive-view `AGENTS.md` gotcha now says filters stay one button per group.

## Prior art

- #13560 (feat, drive): replaced the hand-built row with one `ListFilterDropdown`; this fix restores the row and keeps its reuse of the shared menu parts.
- #6500 (fix, filters): reused `FilterSubmenu` interiors inside new list filter menus, the same reuse this fix makes per button.
- #7568 (fix, drive): Drive's filter count badge and ID-keyed menu groups, which the pills replace on the row.
