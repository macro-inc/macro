---
pr: 8138
title: "fix(sheets): keep dropdown lists beside their cell and switch in one click"
date: 2026-10-16
area: "sheets"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-spreadsheet/README.md"
  - "apps/web/src/features/block-spreadsheet/browser-test/README.md"
  - "apps/web/src/features/block-spreadsheet/browser-test/dropdowns.browser.e2e.ts"
  - "apps/web/src/features/block-spreadsheet/browser-test/spreadsheet.mobile.e2e.ts"
  - "apps/web/src/features/block-spreadsheet/components/CellListMenu.tsx"
  - "apps/web/src/features/block-spreadsheet/components/SpreadsheetGrid.tsx"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: backfilled
---

# fix(sheets): keep dropdown lists beside their cell and switch in one click

[#8138](https://github.com/macro-inc/macro/pull/8138), merged 2026-10-16.

## Symptom

_not recorded_

## Root cause

MACRO-3878. Jackson's financial-spreadsheet stress test (Sheets feedback): an in-cell dropdown list should not blur the sheet or open over it, and Excel/Sheets let you keep working with other dropdowns while one is open.

Reproduced in the spreadsheet browser fixture:

- The list was anchored to the cell's 18px arrow button. Near the bottom of the grid it flipped up over the formula bar and onto the cell being edited, and after scrolling it could overflow onto the footer.
- With a list open, clicking another dropdown cell only closed the list, so switching took two clicks.
- On touch devices, the glass menu surface applied a backdrop blur.
- On touch devices, tapping a cell without a dropdown hid the list but left its open state behind, so returning to the original cell popped the list open again.

## Fix

```
before: list anchored to the arrow       after: list anchored to the cell box

  [ C12      ][v]                           ┌ list ┐  (flips above when there is
  ┌ list ┐ <- flips over the cell           └──────┘   no room below; beside if
  [ C12 covered ]                           [ C12      ][v]   neither fits)
```

The list is still the shared `@ui` `Dropdown` (non-modal Kobalte menu). It now uses a custom anchor rect, fallback placements and the popper's available-height variable. The grid owns switching. When the mouse presses another dropdown cell, it keeps Kobalte from closing the list; then the cell's own press handler (mouse or touch tap) closes the list or reopens it on the pressed cell.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-spreadsheet/browser-test/README.md`
- `apps/web/src/features/block-spreadsheet/browser-test/dropdowns.browser.e2e.ts`
- `apps/web/src/features/block-spreadsheet/browser-test/spreadsheet.mobile.e2e.ts`

## Prior art

_not recorded_
