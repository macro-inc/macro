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
source: enriched
---

# fix(database): fit view tabs and controls on phones

[#12038](https://github.com/macro-inc/macro/pull/12038), merged 2026-11-25.

## Symptom

On phones, database header controls squeezed the table tabs out of view, and the floating header and dock covered parts of the table. A column type submenu could open beyond the pane.

## Root cause

The touch layout put table navigation into fixed-width header chrome and did not reserve sufficient space for the in-flow controls and footer.

## Fix

The database block reserves the touch inset and places table selection and view controls in two in-flow rows. Phone table switching uses a menu, while the column type chooser stays inside the drawer.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/database/browser-test/toolbar.browser.e2e.ts` covers the toolbar, and `apps/web/src/features/database/views/mobile/column-menu-drawer.test.tsx` covers the touch column menu.

## Prior art

None found.
