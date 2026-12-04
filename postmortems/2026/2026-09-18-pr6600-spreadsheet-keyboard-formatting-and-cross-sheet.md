---
pr: 6600
title: "Fix spreadsheet keyboard, formatting, and cross-sheet editing"
date: 2026-09-18
area: "unknown"
crates:
  - "spreadsheet"
  - "web"
paths:
  - "apps/web/src/components/view-shell/ViewBreadcrumbs.test.tsx"
  - "apps/web/src/components/view-shell/ViewBreadcrumbs.tsx"
  - "apps/web/src/features/block-spreadsheet/browser-test/README.md"
  - "apps/web/src/features/block-spreadsheet/browser-test/colors.browser.e2e.ts"
  - "apps/web/src/features/block-spreadsheet/browser-test/editor-interactions.browser.e2e.ts"
  - "apps/web/src/features/block-spreadsheet/browser-test/fixture.tsx"
  - "apps/web/src/features/block-spreadsheet/browser-test/formatting.browser.e2e.ts"
  - "apps/web/src/features/block-spreadsheet/components/SpreadsheetGrid.test.tsx"
  - "apps/web/src/features/block-spreadsheet/components/SpreadsheetGrid.tsx"
  - "apps/web/src/features/block-spreadsheet/components/SpreadsheetSheetTabs.tsx"
  - "apps/web/src/features/block-spreadsheet/components/cell-colors.test.ts"
  - "apps/web/src/features/block-spreadsheet/components/cell-colors.ts"
  - "apps/web/src/features/block-spreadsheet/core/cell-input.test.ts"
  - "apps/web/src/features/block-spreadsheet/core/cell-input.ts"
  - "apps/web/src/features/block-spreadsheet/core/formula-reference.test.ts"
  - "apps/web/src/features/block-spreadsheet/core/formula-reference.ts"
  - "apps/web/src/features/block-spreadsheet/core/selection-formatting.test.ts"
  - "apps/web/src/features/block-spreadsheet/core/selection-formatting.ts"
  - "apps/web/src/features/block-spreadsheet/primitives/create-grid-controller.test.ts"
  - "apps/web/src/features/block-spreadsheet/primitives/create-grid-controller.ts"
  - "apps/web/src/features/block-spreadsheet/primitives/create-spreadsheet-store.ts"
  - "apps/web/src/features/block-spreadsheet/views/SpreadsheetEditor.tsx"
  - "apps/web/src/lib/core/util/isEditableInput.ts"
  - "docs/AGENT_GUIDE/documents.md"
  - "packages/spreadsheet/src/ai-formatting.test.ts"
  - "packages/spreadsheet/src/ai-workbook.test.ts"
  - "packages/spreadsheet/src/cell-copy.test.ts"
  - "packages/spreadsheet/src/cell-copy.ts"
  - "packages/spreadsheet/src/fill-series.ts"
severity: user-facing
source: backfilled
---

# Fix spreadsheet keyboard, formatting, and cross-sheet editing

[#6600](https://github.com/macro-inc/macro/pull/6600), merged 2026-09-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

- Frontend regression suite: 544 tests passed, including display-color regressions.
- Shared spreadsheet/AI worker tests: 31 passed, including real IronCalc/CRDT formatting, cross-sheet formulas, numeric sequences, and month-end dates.
- Breadcrumb and drive navigation tests: 3 passed.
- Desktop Chromium browser suite: 33 passed. Added real XLSX import/theme-switch/export color preservation and normal-keystroke cross-sheet picking; interaction/formatting tests exercise the production mention editor and app hotkeys.
- Mobile browser suite: 13 passed, 1 expected skip (native Android swipe check on WebKit).
- Web TypeScript check and `just check` passed.
- Manually exercised selected-cell typing, Files breadcrumbs, and repeated split resizing in Chrome. Verified imported-workbook dark-mode rendering locally and normal typing, cross-sheet picking, and fill formatting in a saved workbook on the PR preview.

## Prior art

_not recorded_
