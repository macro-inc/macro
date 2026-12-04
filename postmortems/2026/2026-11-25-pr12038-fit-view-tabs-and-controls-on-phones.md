---
pr: 12038
title: "fix(database): fit view tabs and controls on phones"
date: 2026-11-25
area: "database"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/mobile-header/mobile-header.test.tsx"
  - "apps/web/src/components/app/mobile-header/mobile-header.tsx"
  - "apps/web/src/components/app/split-layout/components/SplitFileMenu.tsx"
  - "apps/web/src/features/block-database/component/Block.tsx"
  - "apps/web/src/features/block-database/component/TopBar.tsx"
  - "apps/web/src/features/block-database/database-page-controls.tsx"
  - "apps/web/src/features/block-database/views/database-page-actions.tsx"
  - "apps/web/src/features/block-database/views/mobile/database-header.tsx"
  - "apps/web/src/features/block-database/views/shared/database-header.tsx"
  - "apps/web/src/features/block-database/views/shared/database-title-menu.test.ts"
  - "apps/web/src/features/block-database/views/shared/database-title-menu.ts"
  - "apps/web/src/features/block-database/views/shared/database-transfers.tsx"
  - "apps/web/src/features/database/browser-test/toolbar.browser.e2e.ts"
  - "apps/web/src/features/database/browser-test/toolbar.html"
  - "apps/web/src/features/database/browser-test/toolbar.tsx"
  - "apps/web/src/features/database/components/column-type-menu.tsx"
  - "apps/web/src/features/database/components/database-column-header.tsx"
  - "apps/web/src/features/database/components/database-editor-toolbar.tsx"
  - "apps/web/src/features/database/components/database-toolbar.tsx"
  - "apps/web/src/features/database/components/reveal-in-rail.test.ts"
  - "apps/web/src/features/database/components/reveal-in-rail.ts"
  - "apps/web/src/features/database/components/table-navigation.tsx"
  - "apps/web/src/features/database/context/column-menu.ts"
  - "apps/web/src/features/database/views/mobile/column-menu-drawer.test.tsx"
  - "apps/web/src/features/database/views/mobile/column-menu-drawer.tsx"
  - "apps/web/src/features/database/views/mobile/database-toolbar.tsx"
  - "apps/web/src/features/database/views/mobile/new-table-dialog.tsx"
  - "apps/web/src/features/database/views/mobile/no-tables.tsx"
  - "apps/web/src/features/database/views/mobile/table-picker.tsx"
  - "docs/agent-guide/databases.md"
  - "rules/ast-grep/tsx-no-device-composition.yml"
severity: user-facing
source: backfilled
---

# fix(database): fit view tabs and controls on phones

[#12038](https://github.com/macro-inc/macro/pull/12038), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

On touch devices the database page drew its view tabs and toolbar under the floating split header, and the table's footer under the dock. On phones the header also squeezed the table tabs to nothing, so a database's other tables could not be opened at all; it left the database title about two characters; and a column's **Change type** opened a submenu beside its menu, off the edge of a narrow pane.

Task: https://macro.com/app/task/01a1f5e5-922a-7109-b4ac-f06134821312

## Fix

Phone, before and after:

```
before                               after
[db][...][< +][AI][share][link][i]   [db title, as wide as it needs v][share][i]
 views + toolbar under the header    [Table 1 v]            [+ New][search]
 (no table tabs, 2-letter title)     [All records][Active]..[filter][sort][...]
 table ... footer under the dock     table ... footer above the dock
```

Design choices:

- **Two in-flow rows instead of more header.** The header has no room at 320 to 430 px, so the page reserves `--mobile-content-inset-top` (the pattern other in-flow headers use) and lays out "what is open" (table, New record, search) above "how it is shown" (views, filter, sort).
- **A menu for tables, a scrolling rail for views.** A phone shows one or two tabs per row; a list is the faster way through nine tables. Views stay tabs because switching them is the common action, and the selected tab is now scrolled into view.
- **One overflow menu.** Creating, renaming and deleting a view move into **View actions**; filter, sort, search and New record keep their own buttons.
- **The header follows the shared mobile header** that documents and forms use: the title with its menu, the access badge, Share and Info. Everything else the desktop header shows moves into the title menu, as channels do with Ask Macro: **Ask Macro** (the desktop AI button), Rename, Copy Link, Copy ID, Favorite, Change icon, Duplicate, Move to folder, Import CSV, Webhooks, Download table as CSV, Delete. The menu starts with the whole name, and the title is a button for keyboards and screen readers.
- **A column's menu is a sheet on touch.** Change type shows the current type and opens the list of types in the same sheet, with Back, since a phone has no room for a submenu. It runs the same type-change and conversion code as the dropdown.
- **Tablets keep the header's table tabs**, which fit there; only phones get the table menu. It lists the tables, **New table** (a dialog asks for the name) and the open table's forms.
- **Shared parts stay in `database/components/`.** The CRM pipeline uses the same toolbar, so the tabs' state and the view options live there instead of a `views/shared/` folder of this page.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/mobile-header/mobile-header.test.tsx`
- `apps/web/src/features/block-database/views/shared/database-title-menu.test.ts`
- `apps/web/src/features/database/browser-test/toolbar.browser.e2e.ts`
- `apps/web/src/features/database/browser-test/toolbar.html`
- `apps/web/src/features/database/browser-test/toolbar.tsx`
- `apps/web/src/features/database/components/reveal-in-rail.test.ts`
- `apps/web/src/features/database/views/mobile/column-menu-drawer.test.tsx`

## Prior art

_not recorded_
