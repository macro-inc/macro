---
pr: 8126
title: "fix(sheets): make gridlines visible and save them per sheet"
date: 2026-10-16
area: "sheets"
crates:
  - "spreadsheet"
  - "web"
paths:
  - "apps/web/src/features/block-spreadsheet/README.md"
  - "apps/web/src/features/block-spreadsheet/browser-test/spreadsheet.browser.e2e.ts"
  - "apps/web/src/features/block-spreadsheet/components/SpreadsheetActionMenus.tsx"
  - "apps/web/src/features/block-spreadsheet/components/SpreadsheetGrid.test.tsx"
  - "apps/web/src/features/block-spreadsheet/components/SpreadsheetGrid.tsx"
  - "apps/web/src/features/block-spreadsheet/components/SpreadsheetSkeleton.tsx"
  - "apps/web/src/features/block-spreadsheet/components/SpreadsheetToolbar.test.tsx"
  - "apps/web/src/features/block-spreadsheet/views/SpreadsheetEditor.tsx"
  - "docs/agent-guide/documents.md"
  - "packages/spreadsheet/src/workbook-metadata.ts"
severity: user-facing
source: enriched
---

# fix(sheets): make gridlines visible and save them per sheet

[#8126](https://github.com/macro-inc/macro/pull/8126), merged 2026-10-16.

## Symptom

Spreadsheet gridlines were hard to see in dark themes, and a gridline toggle was lost on reload or applied across sheets.

## Root cause

The grid used low-contrast theme borders, and its visibility was local state instead of the active sheet's `metadata.gridlines`.

## Fix

`SpreadsheetGrid.tsx` draws gridlines with 12% theme ink and accounts for fills and borders. The action saves visibility on the active sheet so it persists and maps to the Excel setting. Read-only users cannot toggle it.

## How it was found

Spreadsheet testing identified weak contrast and the missing per-sheet behavior.

## Prevention

`apps/web/src/features/block-spreadsheet/components/SpreadsheetGrid.test.tsx`, `SpreadsheetToolbar.test.tsx`, and `browser-test/spreadsheet.browser.e2e.ts` add coverage for gridline display and controls.

## Prior art

None found.
